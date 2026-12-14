//! Synthetic launch tokens and loopback only. Never print responses or secrets.
use std::{net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

struct Server {
    addr: SocketAddr,
    task: tokio::task::JoinHandle<()>,
    dir: tempfile::TempDir,
    launch: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn launch_files(dir: &std::path::Path) -> impl Iterator<Item = std::fs::DirEntry> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(Result::unwrap)
        .filter(|e| e.file_name().to_str().unwrap().starts_with("owner-"))
}

impl Server {
    async fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let pool = caskhead::storage::open(dir.path()).await.unwrap();
        Self::with_pool(dir, pool).await
    }

    async fn with_pool(dir: tempfile::TempDir, pool: sqlx::SqlitePool) -> Self {
        let listener = caskhead::web::bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let router = caskhead::web::owner_router(addr.port(), &pool).unwrap();
        let file = launch_files(dir.path()).next().unwrap();
        assert!(file.file_name().to_str().unwrap().starts_with("owner-"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
        let launch = std::fs::read_to_string(file.path())
            .unwrap()
            .trim()
            .to_string();
        assert_eq!(launch.len(), 64);
        let task = tokio::spawn(async move {
            caskhead::web::serve(listener, router, std::future::pending())
                .await
                .unwrap();
        });
        Self {
            addr,
            task,
            dir,
            launch,
        }
    }

    async fn send(&self, route: &str, headers: &str, body: &str, status: u16) -> String {
        self.request(
            route,
            headers,
            "application/x-www-form-urlencoded",
            body,
            status,
        )
        .await
    }

    async fn filters(&self, headers: &str, body: &str, status: u16) -> String {
        self.request(
            "POST /owner/filters",
            headers,
            "application/json",
            body,
            status,
        )
        .await
    }

    async fn request(
        &self,
        route: &str,
        headers: &str,
        mime: &str,
        body: &str,
        status: u16,
    ) -> String {
        // Only the deliberate handler timeout needs more than five seconds.
        let limit = if status == 408 { 8 } else { 5 };
        timeout(Duration::from_secs(limit), async {
            let mut conn = TcpStream::connect(self.addr).await.unwrap();
            let request = format!("{route} HTTP/1.1\r\nHost: {}\r\n{headers}Content-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", self.addr, body.len());
            conn.write_all(request.as_bytes()).await.unwrap();
            let mut response = String::new();
            conn.read_to_string(&mut response).await.unwrap();
            assert!(response.starts_with(&format!("HTTP/1.1 {status} ")), "unexpected status: {}", response.lines().next().unwrap_or_default());
            assert!(!response.contains(&self.launch));
            for header in ["cache-control: no-store", "referrer-policy: no-referrer", "x-content-type-options: nosniff", "frame-ancestors 'none'"] {
                assert!(response.contains(header));
            }
            response
        }).await.unwrap()
    }

    fn origin(&self) -> String {
        format!("Origin: http://{}\r\n", self.addr)
    }

    async fn login(&self) -> String {
        let body = format!("token={}", self.launch);
        let response = self
            .send("POST /owner/login", &self.origin(), &body, 303)
            .await;
        assert!(response.contains("location: /owner\r\n"));
        assert!(launch_files(self.dir.path()).next().is_none());
        let cookie = response
            .lines()
            .find_map(|l| l.strip_prefix("set-cookie: "))
            .unwrap();
        for attr in ["HttpOnly", "SameSite=Strict", "Path=/owner"] {
            assert!(cookie.contains(attr));
        }
        assert!(!cookie.contains("Domain="));
        format!("Cookie: {}\r\n", cookie.split(';').next().unwrap())
    }
}

#[tokio::test]
async fn rejects_cross_origin_rebinding_replay_and_oversize() {
    let server = Server::start().await;
    server.send("GET /owner", "", "", 401).await;
    let page = server.send("GET /owner/login", "", "", 200).await;
    assert!(page.contains("type=\"password\""));
    let body = format!("token={}", server.launch);
    for headers in [
        String::new(),
        "Origin: null\r\n".into(),
        "Origin: http://untrusted.invalid\r\n".into(),
        format!("{}{}", server.origin(), server.origin()),
    ] {
        server.send("POST /owner/login", &headers, &body, 403).await;
    }
    server
        .send(
            "POST /owner/login",
            &format!("{}Host: untrusted.invalid\r\n", server.origin()),
            &body,
            400,
        )
        .await;
    server
        .send(
            "POST /owner/login",
            &server.origin(),
            &"x".repeat(1024),
            413,
        )
        .await;
    server
        .send(
            "POST /owner/login",
            &server.origin(),
            &format!("token={}", "0".repeat(64)),
            401,
        )
        .await;
    let cookie = server.login().await;
    server
        .send("POST /owner/login", &server.origin(), &body, 401)
        .await;
    server
        .send("GET /owner", &format!("{cookie}{cookie}"), "", 401)
        .await;
    let next = Server::start().await;
    next.send("GET /owner", &cookie, "", 401).await;
    next.send("POST /owner/login", &next.origin(), &body, 401)
        .await;
}

#[tokio::test]
async fn collection_is_private_escaped_and_paged() {
    let server = Server::start().await;
    server.send("GET /owner/collection", "", "", 401).await;
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    assert!(account.contains("href=\"/owner/collection\""));
    let guard = "<script src=\"/owner/history.js\"></script>";
    assert!(account.contains(guard));
    let style = "<link rel=\"stylesheet\" href=\"/owner/collection.css\">";
    let login = server.send("GET /owner/login", "", "", 200).await;
    assert!(login.contains(style) && account.contains(style));
    let css = server.send("GET /owner/collection.css", "", "", 200).await;
    assert!(css.contains("content-type: text/css"));
    let script = server.send("GET /owner/history.js", "", "", 200).await;
    assert!(script.contains("content-type: text/javascript"));
    let empty = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(empty.contains(guard) && empty.contains(style));
    assert!(empty.contains("No bottles"));
    assert!(!empty.contains("Next page"));

    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name, brand, notes) VALUES(zeroblob(16), '<script>Sample</script>', 'A & B', 'private memo');
         WITH RECURSIVE nums(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM nums WHERE n<27)
         INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status, location, archive_at)
         SELECT CAST(printf('%016d',n) AS BLOB), zeroblob(16), 750, 350, 'opened',
                printf('Shelf <%02d>',n), CASE WHEN n=27 THEN CURRENT_TIMESTAMP END FROM nums;",
    ).execute(&pool).await.unwrap();
    pool.close().await;
    let first = server.send("GET /owner/collection", &cookie, "", 200).await;
    for text in [
        "<h1>Collection</h1>",
        "&lt;script&gt;Sample&lt;/script&gt;",
        "A &amp; B",
        "Shelf &lt;25&gt;",
        "Opened",
        "350 of 750 mL",
        "href=\"/owner/collection/2\"",
        "Next page",
    ] {
        assert!(first.contains(text), "missing {text}");
    }
    for text in [
        "<script>Sample",
        "private memo",
        "Shelf &lt;26",
        "Previous page",
    ] {
        assert!(!first.contains(text));
    }
    let second = server
        .send("GET /owner/collection/2", &cookie, "", 200)
        .await;
    assert!(second.contains(guard));
    assert!(second.contains("Previous page"));
    assert!(second.contains("Shelf &lt;26&gt;"));
    assert!(!second.contains("Shelf &lt;27") && !second.contains("Next page"));
    server
        .send("GET /owner/collection/0", &cookie, "", 400)
        .await;
    server.send("GET /owner/collection/2", "", "", 401).await;
    let hidden = server.send("GET /owner/collection", "", "", 401).await;
    assert!(!hidden.contains("Sample"));
}

#[tokio::test]
async fn private_filters_combine_persist_across_pages_and_clear() {
    let server = Server::start().await;
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name, type) VALUES(zeroblob(16), 'Sample', 'Rye');
         WITH RECURSIVE nums(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM nums WHERE n<29)
         INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status, location, archive_at)
         SELECT CAST(printf('%016d',n) AS BLOB), zeroblob(16), 750, 500-n, 'opened',
                CASE WHEN n=28 THEN 'Other' ELSE 'Shelf' END, CASE WHEN n=29 THEN CURRENT_TIMESTAMP END FROM nums;
         INSERT INTO bottle_metadata SELECT id,revision FROM bottle WHERE archive_at IS NULL AND remaining_ml != 473;
         INSERT INTO bottle_tag SELECT bottle_id,revision,'gift' FROM bottle_metadata;",
    ).execute(&pool).await.unwrap();
    pool.close().await;
    let first = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(first.contains("action=\"/owner/filters\""));
    assert!(first.contains("id=\"filter-error\" role=\"alert\""));
    for name in ["search", "kind", "location", "tag"] {
        let limit = if name == "tag" { 64 } else { 512 };
        let field = first
            .split_once(&format!("id=\"filter-{name}\" name=\"{name}\""))
            .unwrap()
            .1
            .split_once('>')
            .unwrap()
            .0;
        // maxlength silently turns an overlong ASCII entry into a valid prefix.
        assert!(!field.contains("maxlength="));
        assert!(field.contains(&format!("data-max-bytes=\"{limit}\"")));
    }
    let csrf = csrf_value(&first);
    let mut input = serde_json::json!({"csrf":csrf,"search":"sample","kind":"rye","location":"Shelf","tag":"Gift","status":"opened","sort":"remaining","archived":false});
    let body = input.to_string();
    server.filters(&cookie, &body, 403).await;
    server.filters(&server.origin(), &body, 401).await;
    for bad in [
        "{}".to_owned(),
        format!(r#"{{"csrf":"{csrf}","clear":true,"page":2}}"#),
        format!(r#"{{"csrf":"{csrf}","clear":true,"clear":true}}"#),
        format!(r#"["{csrf}",true]"#),
    ] {
        server.filters(&headers, &bad, 400).await;
    }
    server.filters(&headers, &"x".repeat(12289), 413).await;
    server
        .send("POST /owner/filters", &headers, &body, 415)
        .await;
    let mut boundary = input.clone();
    boundary["tag"] = "é".repeat(32).into();
    server.filters(&headers, &boundary.to_string(), 303).await;
    boundary["tag"] = "é".repeat(33).into();
    server.filters(&headers, &boundary.to_string(), 422).await;
    let retained = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(retained.contains(&format!("value=\"{}\"", "é".repeat(32))));
    let reply = server.filters(&headers, &body, 303).await;
    assert!(reply.contains("location: /owner/collection\r\n"));
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(page.contains("474 of 750") && page.contains("Next page"));
    assert!(
        !page.contains("499 of 750") && !page.contains("473 of 750") && !page.contains("Other")
    );
    input["sort"] = "unknown".into();
    server.filters(&headers, &input.to_string(), 422).await;
    input["sort"] = "name".into();
    input["tag"] = "x".repeat(65).into();
    server.filters(&headers, &input.to_string(), 422).await;
    input["tag"] = "".into();
    input["csrf"] = "0".repeat(64).into();
    server.filters(&headers, &input.to_string(), 403).await;
    let second = server
        .send("GET /owner/collection/2", &cookie, "", 200)
        .await;
    assert!(second.contains("499 of 750") && second.contains("value=\"Gift\""));
    assert_eq!(second.matches("<li>").count(), 1);
    input["csrf"] = csrf.into();
    input["archived"] = true.into();
    server.filters(&headers, &input.to_string(), 303).await;
    let second = server
        .send("GET /owner/collection/2", &cookie, "", 200)
        .await;
    assert!(second.contains("Archived · Opened") && second.contains("471 of 750"));
    for (name, value) in [("status", "sealed"), ("kind", "Malt")] {
        let mut excluded = input.clone();
        excluded[name] = value.into();
        server.filters(&headers, &excluded.to_string(), 303).await;
        let empty = server.send("GET /owner/collection", &cookie, "", 200).await;
        assert!(empty.contains("No bottles"));
    }
    input["search"] = "\"><script>".into();
    server.filters(&headers, &input.to_string(), 303).await;
    let empty = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(empty.contains("No bottles") && empty.contains("Clear filters"));
    assert!(empty.contains("&quot;&gt;&lt;script&gt;") && !empty.contains("<script>"));
    let reset = serde_json::json!({"csrf":csrf,"clear":true}).to_string();
    server.filters(&headers, &reset, 303).await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(page.contains("499 of 750") && !page.contains("474 of 750"));
    server
        .send("POST /owner/logout", &headers, &format!("csrf={csrf}"), 303)
        .await;
    server.filters(&headers, &body, 401).await;
}

#[tokio::test]
async fn collection_errors_offer_safe_recovery() {
    let server = Server::start().await;
    let cookie = server.login().await;
    server.send("GET /owner/collection/00", "", "", 401).await;
    for page in ["0", "01", "4294967296", "private-sample"] {
        let reply = server
            .send(&format!("GET /owner/collection/{page}"), &cookie, "", 400)
            .await;
        assert!(reply.contains("<h1>Invalid page number</h1>"));
        assert!(reply.contains("href=\"/owner/collection\""));
        assert!(reply.contains("name=\"viewport\""));
        assert!(!reply.contains("private-sample"));
    }
    let past_end = server
        .send("GET /owner/collection/4294967295", &cookie, "", 200)
        .await;
    assert!(past_end.contains("No bottles") && past_end.contains("First page"));

    // Simulate unavailable storage in this disposable collection only.
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::query("ALTER TABLE bottle RENAME TO private_sample")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    let failure = server.send("GET /owner/collection", &cookie, "", 500).await;
    assert!(failure.contains("<h1>Collection unavailable</h1>"));
    assert!(failure.contains("href=\"/owner\""));
    assert!(failure.contains("name=\"viewport\""));
    assert!(!failure.contains("no such table") && !failure.contains("private_sample"));
    server.send("GET /owner", &cookie, "", 200).await;
}

// Pause the first SQL connection after authentication, without sleeps or
// a production test hook. Account and logout do not require the database.
async fn paused_collection() -> (
    Server,
    std::sync::Arc<tokio::sync::Notify>,
    std::sync::Arc<tokio::sync::Notify>,
) {
    use std::sync::Arc;
    use tokio::sync::Notify;
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Private sample');
        INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
        VALUES(zeroblob(16),zeroblob(16),750,750,'sealed');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let options = pool.connect_options();
    pool.close().await;
    let started = Arc::new(Notify::new());
    let resume = Arc::new(Notify::new());
    let (signal, gate) = (started.clone(), resume.clone());
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .after_connect(move |_, _| {
            let gate = gate.clone();
            signal.notify_one();
            Box::pin(async move {
                gate.notified().await;
                Ok(())
            })
        })
        .connect_lazy_with((*options).clone());
    (Server::with_pool(dir, pool).await, started, resume)
}

#[tokio::test]
async fn collection_timeout_offers_safe_recovery() {
    let (server, _, resume) = paused_collection().await;
    let cookie = server.login().await;
    let reply = server
        .send("GET /owner/collection/1", &cookie, "", 408)
        .await;
    assert!(reply.contains("<h1>Collection timed out</h1>"));
    assert!(reply.contains("href=\"/owner/collection\""));
    assert!(reply.contains("href=\"/owner\""));
    assert!(!reply.contains("Private sample") && !reply.contains("csrf"));
    resume.notify_one();
    let recovered = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(recovered.contains("Private sample"));
}

#[tokio::test]
async fn logout_during_collection_read_withholds_results() {
    let (server, started, resume) = paused_collection().await;
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let read = server.send("GET /owner/collection", &cookie, "", 401);
    let logout = async {
        timeout(Duration::from_secs(3), started.notified())
            .await
            .unwrap();
        server
            .send(
                "POST /owner/logout",
                &format!("{}{cookie}", server.origin()),
                &format!("csrf={csrf}"),
                303,
            )
            .await;
        resume.notify_one();
    };
    let (reply, ()) = tokio::join!(read, logout);
    assert!(reply.contains("<h1>Sign-in required</h1>"));
    assert!(!reply.contains("Private sample") && !reply.contains(csrf));
}

#[tokio::test]
async fn add_sealed_bottle_requires_confirmation_and_saves_once() {
    const GET: &str = "GET /owner/new";
    const POST: &str = "POST /owner/new";
    const JSON: &str = "application/json";
    let server = Server::start().await;
    server.send(GET, "", "", 401).await;
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let collection = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(collection.contains("href=\"/owner/new\""));
    let form = server.send(GET, &cookie, "", 200).await;
    assert!(form.contains("/owner/history.js") && form.contains("/owner/new.js"));
    let csrf = csrf_value(&form);
    let draft = form
        .split_once("name=\"draft\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    assert_eq!(draft.len(), 64);
    assert!(!server.send(GET, &cookie, "", 200).await.contains(draft));
    let valid = serde_json::json!({"csrf":csrf,"draft":draft,"confirm":true,"name":"Sample <Rye>","brand":"A & B","capacity_ml":700,"location":"Shelf 1"});
    let body = valid.to_string();
    server.request(POST, &cookie, JSON, &body, 403).await;
    server
        .request(POST, &server.origin(), JSON, &body, 401)
        .await;
    server.send(POST, &headers, &body, 415).await;
    server
        .request(POST, &headers, JSON, &"x".repeat(12289), 413)
        .await;
    for malformed in [
        format!(r#"["{csrf}","{draft}",true,"Sample","",700,""]"#),
        body.replacen('{', r#"{"confirm":false,"#, 1),
        body.replace(r#""confirm":true,"#, ""),
    ] {
        server.request(POST, &headers, JSON, &malformed, 400).await;
    }
    for (field, value, status) in [
        ("csrf", "invalid".into(), 403),
        ("confirm", false.into(), 422),
        ("draft", "0".repeat(64).into(), 422),
        ("draft", "é".repeat(32).into(), 422),
        ("capacity_ml", 0.into(), 422),
        ("capacity_ml", (-1).into(), 400),
        ("capacity_ml", 4_294_967_296u64.into(), 400),
        ("name", " ".into(), 422),
        ("brand", "é".repeat(257).into(), 422),
        ("location", "\n".into(), 422),
        ("extra", true.into(), 400),
    ] {
        let mut bad = valid.clone();
        bad[field] = value;
        let reply = server
            .request(POST, &headers, JSON, &bad.to_string(), status)
            .await;
        assert!(!reply.contains("Sample") && !reply.contains(csrf));
    }
    let before = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(before.contains("No bottles"));
    let saved = server.request(POST, &headers, JSON, &body, 303).await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    server.request(POST, &headers, JSON, &body, 409).await;
    let changed = body.replace("Sample", "Changed");
    server.request(POST, &headers, JSON, &changed, 409).await;
    let after = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(after.matches("Sample &lt;Rye&gt;").count(), 1);
    assert!(
        after.contains("A &amp; B")
            && after.contains("Sealed · 700 of 700 mL")
            && after.contains("Shelf 1")
    );
    server
        .send("POST /owner/logout", &headers, &format!("csrf={csrf}"), 303)
        .await;
    server.request(POST, &headers, JSON, &body, 401).await;
}

#[tokio::test]
async fn another_bottle_uses_only_the_reviewed_release_once() {
    const POST: &str = "POST /owner/new";
    const JSON: &str = "application/json";
    const ID: &str = "4216a803f80e46b18b70f45356a22103";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name, brand) VALUES(x'4216a803f80e46b18b70f45356a22103','<Rye>', 'A & B');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location)
         SELECT zeroblob(16),id,750,250,'opened','Old' FROM release;",
    ).execute(&pool).await.unwrap();
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(page.contains(&format!(r#"data-release="{ID}" data-revision="1""#)));
    assert!(page.contains("Add another") && page.contains("/owner/new.js"));
    assert!(page.contains(r#"<div id="release-0"><h2>&lt;Rye&gt;</h2><p>A &amp; B</p></div>"#));
    assert!(page.contains(r#"id="another-0" aria-labelledby="another-0 release-0""#));
    let draft = page
        .split_once("name=\"draft\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    assert_eq!(draft.len(), 32);
    let mut entry = serde_json::json!({"csrf":csrf_value(&page), "confirm":true, "draft":draft, "release":ID, "revision":"1", "capacity_ml":700, "location":"New"});
    let body = entry.to_string();
    server
        .request(POST, &server.origin(), JSON, &body, 401)
        .await;
    server.request(POST, &cookie, JSON, &body, 403).await;
    for (field, value, status) in [
        ("csrf", "wrong".into(), 403),
        ("confirm", false.into(), 422),
        ("draft", "0".repeat(32).into(), 422),
        ("release", "é".repeat(16).into(), 422),
        ("release", "0".repeat(32).into(), 404),
        ("revision", "0".into(), 422),
        ("revision", "1.1".into(), 422),
        ("capacity_ml", 0.into(), 422),
        ("name", "replacement".into(), 400),
        ("location", "\r".into(), 422),
    ] {
        let mut bad = entry.clone();
        bad[field] = value;
        server
            .request(POST, &headers, JSON, &bad.to_string(), status)
            .await;
    }
    for extra in [
        r#""revision":"1""#,
        r#""name":"Other","brand":"""#,
        r#""unknown":true"#,
    ] {
        let mixed = body.replacen('{', &format!("{{{extra},"), 1);
        server.request(POST, &headers, JSON, &mixed, 400).await;
    }
    sqlx::query("UPDATE release SET name='Changed', revision=revision+1")
        .execute(&pool)
        .await
        .unwrap();
    server.request(POST, &headers, JSON, &body, 409).await;
    entry["revision"] = "2".into();
    let updated = entry.to_string();
    server.request(POST, &headers, JSON, &updated, 303).await;
    server.request(POST, &headers, JSON, &updated, 409).await;
    let saved = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(saved.matches("<h2>Changed</h2>").count(), 2);
    for index in 0..2 {
        let label =
            format!(r#"id="another-{index}" aria-labelledby="another-{index} release-{index}""#);
        assert_eq!(saved.matches(&label).count(), 1);
        assert_eq!(
            saved.matches(&format!(r#"id="release-{index}""#)).count(),
            1
        );
    }
    assert!(saved.contains("Opened · 250 of 750 mL") && saved.contains("Sealed · 700 of 700 mL"));
    assert!(saved.contains("Location: Old") && saved.contains("Location: New"));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM release")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    sqlx::query("UPDATE release SET archive_at=CURRENT_TIMESTAMP, revision=revision+1")
        .execute(&pool)
        .await
        .unwrap();
    let retired = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(!retired.contains("data-release="));
    entry["revision"] = "3".into();
    server
        .request(POST, &headers, JSON, &entry.to_string(), 409)
        .await;
    pool.close().await;
}

fn csrf_value(page: &str) -> &str {
    page.split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

#[tokio::test]
async fn logout_requires_current_cookie_origin_and_csrf() {
    let server = Server::start().await;
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    assert_eq!(csrf.len(), 64);
    assert!(!cookie.contains(csrf));
    let body = format!("csrf={csrf}");
    let headers = format!("{}{cookie}", server.origin());
    // Loopback cookies share a host across ports. A different live server's
    // cookie must not read this account or sign it out, even with valid CSRF.
    let other = Server::start().await;
    let wrong_cookie = other.login().await;
    server.send("GET /owner", &wrong_cookie, "", 401).await;
    server
        .send(
            "POST /owner/logout",
            &format!("{}{wrong_cookie}", server.origin()),
            &body,
            401,
        )
        .await;
    server.send("GET /owner", &cookie, "", 200).await;
    server.send("POST /owner/logout", &cookie, &body, 403).await;
    server
        .send("POST /owner/logout", &server.origin(), &body, 401)
        .await;
    server
        .send(
            "POST /owner/logout",
            &headers,
            &format!("csrf={}", "0".repeat(64)),
            403,
        )
        .await;
    let response = server
        .send("POST /owner/logout", &headers, &body, 303)
        .await;
    assert!(response.contains("Max-Age=0"));
    for route in [
        "GET /owner",
        "GET /owner/collection",
        "GET /owner/collection/2",
    ] {
        let expired = server.send(route, &cookie, "", 401).await;
        assert!(expired.contains("content-type: text/html"));
        assert!(expired.contains("<h1>Sign-in required</h1>"));
        assert!(expired.contains("href=\"/owner/login\""));
        assert!(expired.contains("fresh code"));
        assert!(!expired.contains(csrf) && !expired.contains("<form"));
    }
}
