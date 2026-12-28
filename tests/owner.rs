//! Synthetic launch tokens and loopback only. Never print responses or secrets.
use std::{net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

#[path = "owner/convert.rs"]
mod convert;
#[path = "owner/csv_busy.rs"]
mod csv_busy;
#[path = "owner/csv_failed_staging.rs"]
mod csv_failed_staging;
#[path = "owner/dashboard.rs"]
mod dashboard;
#[path = "owner/drill_edits.rs"]
mod drill_edits;
#[path = "owner/drill_purchases.rs"]
mod drill_purchases;
#[path = "owner/drill_restored.rs"]
mod drill_restored;
#[path = "owner/export_count.rs"]
mod export_count;
#[path = "owner/filter_race.rs"]
mod filter_race;
#[path = "owner/flights.rs"]
mod flights;
#[path = "owner/import.rs"]
mod import;
#[path = "owner/import_filtered.rs"]
mod import_filtered;
#[path = "owner/import_guards.rs"]
mod import_guards;
#[path = "owner/import_logout.rs"]
mod import_logout;
#[path = "owner/infinity.rs"]
mod infinity;
#[path = "owner/inventory_drill.rs"]
mod inventory_drill;
#[path = "owner/json_cli_transfer.rs"]
mod json_cli_transfer;
#[path = "owner/json_owner_edits.rs"]
mod json_owner_edits;
#[path = "owner/json_roundtrip.rs"]
mod json_roundtrip;
#[path = "owner/lifecycle_contents.rs"]
mod lifecycle_contents;
#[path = "owner/lifecycle_filters.rs"]
mod lifecycle_filters;
#[path = "owner/lifecycle_history.rs"]
mod lifecycle_history;
#[path = "owner/lifecycle_recovery.rs"]
mod lifecycle_recovery;
#[path = "owner/offline_assets.rs"]
mod offline_assets;
#[path = "owner/offline_inventory.rs"]
mod offline_inventory;
#[path = "owner/offline_pages.rs"]
mod offline_pages;
#[path = "owner/offline_purchases.rs"]
mod offline_purchases;
#[path = "owner/offline_restart.rs"]
mod offline_restart;
#[path = "owner/offline_skip.rs"]
mod offline_skip;
#[path = "owner/offline_views.rs"]
mod offline_views;
#[path = "support/phone_http.rs"]
mod phone_http;
#[path = "owner/photo_busy.rs"]
mod photo_busy;
#[path = "owner/photo_logout.rs"]
mod photo_logout;
#[path = "owner/photo_rejection.rs"]
mod photo_rejection;
#[path = "owner/print.rs"]
mod print;
#[path = "owner/recovery_compare.rs"]
mod recovery_compare;
#[cfg(feature = "owner-ui")]
#[path = "owner/registry.rs"]
mod registry;
#[path = "owner/restart_filters.rs"]
mod restart_filters;
#[path = "owner/scale_fixture.rs"]
mod scale_fixture;
#[path = "owner/scale_paging.rs"]
mod scale_paging;
#[path = "owner/scale_timing.rs"]
mod scale_timing;
#[path = "owner/sets.rs"]
mod sets;
#[path = "owner/snapshot.rs"]
mod snapshot;
#[path = "owner/snapshot_csv.rs"]
mod snapshot_csv;
#[path = "owner/snapshot_photos.rs"]
mod snapshot_photos;
#[path = "owner/snapshot_writer.rs"]
mod snapshot_writer;
#[cfg(feature = "owner-ui")]
#[path = "owner/ui.rs"]
mod ui;
#[path = "owner/ui_process.rs"]
mod ui_process;
#[path = "owner/ui_selection.rs"]
mod ui_selection;
#[path = "owner/wish.rs"]
mod wish;
#[cfg(unix)]
#[path = "owner/zip_cli.rs"]
mod zip_cli;
#[path = "owner/zip_failed_staging.rs"]
mod zip_failed_staging;
#[cfg(unix)]
#[path = "owner/zip_reopen.rs"]
mod zip_reopen;

use ui_process::{legacy_ui, ui_subprocess};

struct Server {
    addr: SocketAddr,
    router: axum::Router,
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
        Self::with_router(dir, pool, caskhead::web::owner_router).await
    }

    async fn with_router(
        dir: tempfile::TempDir,
        pool: sqlx::SqlitePool,
        make_router: impl FnOnce(u16, &sqlx::SqlitePool) -> std::io::Result<axum::Router>,
    ) -> Self {
        let listener = caskhead::web::bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let router = make_router(addr.port(), &pool).unwrap();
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
        let serving = router.clone();
        let task = tokio::spawn(async move {
            caskhead::web::serve(listener, serving, std::future::pending())
                .await
                .unwrap();
        });
        Self {
            addr,
            router,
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
        body: impl AsRef<[u8]>,
        status: u16,
    ) -> String {
        let body = body.as_ref();
        // Only the deliberate handler timeout needs more than five seconds.
        let limit = if status == 408 { 8 } else { 5 };
        timeout(Duration::from_secs(limit), async {
            let mut conn = TcpStream::connect(self.addr).await.unwrap();
            let mut request = format!("{route} HTTP/1.1\r\nHost: {}\r\n{headers}Content-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", self.addr, body.len()).into_bytes();
            request.extend_from_slice(body);
            conn.write_all(&request).await.unwrap();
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
        assert!(response.contains("location: /owner/collection\r\n"));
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
async fn install_links_are_on_login_and_authenticated_collection_only() {
    let server = Server::start().await;
    let blocked = server.send("GET /owner/collection", "", "", 401).await;
    assert!(!blocked.contains("manifest-src"));
    let login = server.send("GET /owner/login", "", "", 200).await;
    let cookie = server.login().await;
    let collection = server.send("GET /owner/collection", &cookie, "", 200).await;
    for page in [login, collection] {
        assert!(page.contains(r#"rel="manifest" href="/owner/app.webmanifest""#));
        assert!(page.contains(r#"rel="apple-touch-icon" href="/owner/icon-180.png""#));
        assert!(page.contains("manifest-src 'self'"));
        assert!(page.contains("img-src 'self'"));
    }
}

#[tokio::test]
async fn owner_pair_controls_are_absent_by_default() {
    use axum::{body::Body, http::Request};
    use hyper::service::Service;
    use hyper_util::service::TowerToHyperService;

    let server = Server::start().await;
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    assert!(!account.contains("owner-pair-controls"));
    assert!(!account.contains("/owner/pair.js"));
    for request in [
        Request::post("/owner/pair/challenge"),
        Request::post("/owner/pair/revoke"),
        Request::get("/owner/pair.js"),
    ] {
        let request = request
            .header("host", server.addr.to_string())
            .header("origin", format!("http://{}", server.addr))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::empty())
            .unwrap();
        let response = TowerToHyperService::new(server.router.clone())
            .call(request)
            .await
            .unwrap();
        assert_eq!(response.status(), 404);
    }
}

#[tokio::test]
async fn phone_rejections_deliver_status_without_resetting_in_flight_bodies() {
    use caskhead::web::{self, lan_address::LanAddress};
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router_with_entry(address, Default::default(), &pool);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));

    timeout(Duration::from_secs(5), async {
        let body = [b' '; 12 * 1024 + 1];
        for (status, origin, media, length, late) in [
            (403, "", "application/json", 173, true),
            (415, phone_http::ORIGIN, "text/plain", body.len(), true),
            (403, "", "application/json", body.len() - 1, false),
            (413, phone_http::ORIGIN, "application/json", body.len(), false),
        ] {
            let mut socket = TcpStream::connect(addr).await.unwrap();
            let head = format!(
                "POST /bottles HTTP/1.1\r\nHost: {}\r\n{origin}Content-Type: {media}\r\nContent-Length: {length}\r\n\r\n",
                phone_http::HOST
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            if late {
                // Force the early response to race the separate body write.
                assert_ne!(socket.peek(&mut [0]).await.unwrap(), 0);
            }
            socket.write_all(&body[..length]).await.unwrap();
            let mut response = String::new();
            socket.read_to_string(&mut response).await.unwrap();
            assert!(response.starts_with(&format!("HTTP/1.1 {status} ")));
            assert!(response.ends_with("\r\n\r\n"));
            // Linux can deliver EOF yet leave EPIPE pending after a reset.
            assert_eq!(socket.take_error().unwrap().map(|e| e.kind()), None, "{status}");
        }
        stop.send(()).unwrap();
        server.await.unwrap().unwrap();
    })
    .await
    .expect("phone rejection or shutdown stalled");
}

#[tokio::test]
async fn owner_pair_controls_require_authority_and_revoke_both_phone_and_pending_pin() {
    legacy_ui!(owner_pair_controls_require_authority_and_revoke_both_phone_and_pending_pin);
    use caskhead::web::{self, lan_address::LanAddress};
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let sessions = std::sync::Arc::new(tokio::sync::Mutex::new(Default::default()));
    let server = Server::with_router(dir, pool.clone(), |port, pool| {
        caskhead::web::owner_router_with_pairing(port, pool, sessions.clone())
    })
    .await;
    let cookie = server.login().await;
    let headers = format!("{}{}", server.origin(), cookie);
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&account);
    assert!(account.contains("id=\"owner-pair-controls\""));
    assert!(account.contains("src=\"/owner/pair.js\""));
    let script = server.send("GET /owner/pair.js", "", "", 200).await;
    assert!(script.contains("content-type: text/javascript"));
    assert!(script.contains("/owner/pair/challenge"));
    assert!(!script.contains(csrf));
    let challenge = "POST /owner/pair/challenge";
    let revoke = "POST /owner/pair/revoke";
    let pair_body = format!("csrf={csrf}&confirm=pair");
    let revoke_body = format!("csrf={csrf}&confirm=revoke");
    let issue = || async {
        let response = server.send(challenge, &headers, &pair_body, 200).await;
        let (head, digits) = response.split_once("\r\n\r\n").unwrap();
        assert!(!head.contains("set-cookie:"));
        assert!(head.contains("content-type: text/plain"));
        assert!(digits.len() == 8 && digits.bytes().all(|d| d.is_ascii_digit()));
        digits.to_owned()
    };
    let first = issue().await;
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router_with_entry(address.clone(), sessions.clone(), &pool);
    let listener = web::bind(0).await.unwrap();
    let phone_addr = listener.local_addr().unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let phone = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let redeem = |digits, status| {
        phone_http::post(
            phone_addr,
            "/pair/redeem",
            phone_http::ORIGIN,
            digits,
            status,
        )
    };
    let response = redeem(first.as_bytes(), 200).await;
    let (head, secret) = response.split_once("\r\n\r\n").unwrap();
    let phone_cookie = head
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .unwrap();
    let request = axum::http::Request::post("/bottles")
        .header("host", phone_http::HOST)
        .header("origin", address.origin())
        .header("cookie", phone_cookie.split_once(';').unwrap().0)
        .header("x-caskhead-csrf", secret)
        .body(())
        .unwrap();
    let pending = issue().await;
    for (route, body) in [(challenge, &pair_body), (revoke, &revoke_body)] {
        server.send(route, &server.origin(), body, 401).await;
        server.send(route, &cookie, body, 403).await;
        server
            .send(route, &headers, "csrf=wrong&confirm=pair", 403)
            .await;
        server.send(route, &headers, &"x".repeat(129), 413).await;
        server
            .request(route, &headers, "text/plain", body, 415)
            .await;
    }
    assert!(address.authorize_entry_write(request.headers(), &mut *sessions.lock().await));
    let draft = br#"{"draft":"0000000000004000800000000000000100000000000040008000000000000002","confirm":true,"name":"Phone release","brand":"Synthetic","capacity_ml":700,"location":"Kitchen"}"#;
    let credentials = format!(
        "Cookie: {}\r\nX-Caskhead-Csrf: {secret}\r\n",
        phone_cookie.split_once(';').unwrap().0
    );
    let authorized = format!("{}{credentials}", phone_http::ORIGIN);
    let mapping = serde_json::json!({"csrf":csrf, "confirm":true,
        "release":"00000000000040008000000000000001", "revision":"1",
        "format":"EAN_8", "digits":"00000116", "package_ml":700});
    let save = |fields, body, status| {
        phone_http::post_as(
            phone_addr,
            "/bottles",
            fields,
            "application/json",
            body,
            status,
        )
    };
    save(phone_http::ORIGIN, draft, 403).await;
    save(&credentials, draft, 403).await;
    let no_csrf = authorized.split_once("X-Caskhead-Csrf:").unwrap().0;
    save(no_csrf, draft, 403).await;
    let wrong_csrf = format!("{no_csrf}X-Caskhead-Csrf: {csrf}\r\n");
    save(&wrong_csrf, draft, 403).await;
    let duplicate_csrf = format!("{authorized}X-Caskhead-Csrf: {secret}\r\n");
    save(&duplicate_csrf, draft, 403).await;
    let repeated = format!("{authorized}Content-Type: application/json\r\n");
    save(&repeated, draft, 415).await;
    let compressed = format!("{authorized}Content-Encoding: gzip\r\n");
    save(&compressed, draft, 415).await;
    phone_http::post(phone_addr, "/bottles", &authorized, draft, 415).await;
    phone_http::post_as(
        phone_addr,
        "/bottles?save",
        &authorized,
        "application/json",
        draft,
        400,
    )
    .await;
    let oversized = vec![b' '; 12 * 1024 + 1];
    save(&authorized, &oversized, 413).await;
    save(&authorized, b"[]", 400).await;
    let unconfirmed = std::str::from_utf8(draft).unwrap().replace("true", "false");
    save(&authorized, unconfirmed.as_bytes(), 422).await;
    save(&authorized, draft, 201).await;
    save(&authorized, draft, 409).await;
    phone_http::post_as(
        phone_addr,
        "/owner/barcode",
        &authorized,
        "application/json",
        mapping.to_string().as_bytes(),
        404,
    )
    .await;
    server.send(revoke, &headers, &revoke_body, 204).await;
    let fresh = std::str::from_utf8(draft)
        .unwrap()
        .replace("0001", "0003")
        .replace("0002", "0004");
    save(&authorized, fresh.as_bytes(), 403).await;
    let collection = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(collection.contains("Phone release") && collection.contains("Kitchen"));
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM bottle")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    assert!(!address.authorize_entry_write(request.headers(), &mut *sessions.lock().await));
    redeem(pending.as_bytes(), 401).await;
    stop.send(()).unwrap();
    phone.await.unwrap().unwrap();
}

#[tokio::test]
async fn paired_phone_cannot_use_desktop_owner_authority() {
    legacy_ui!(paired_phone_cannot_use_desktop_owner_authority);
    use caskhead::application::phone_credentials::{PhoneAccess, PhoneSessions};
    use std::fmt::Write;

    // A real issued phone credential is independent of the live desktop session.
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Synthetic private sample');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location)
         VALUES(zeroblob(16),zeroblob(16),700,700,'sealed','Synthetic shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let owner_cookie = server.login().await;
    let page = server.send("GET /owner", &owner_cookie, "", 200).await;
    let csrf = csrf_value(&page);

    let mut sessions = PhoneSessions::default();
    let pin = sessions.challenge().unwrap();
    let phone = sessions.redeem(server.addr.ip(), pin.digits()).unwrap();
    assert!(sessions.check(phone.token(), PhoneAccess::Read));
    assert!(sessions.check(
        phone.token(),
        PhoneAccess::Write {
            csrf: Some(phone.csrf())
        }
    ));
    let mut token = String::new();
    for byte in phone.token() {
        write!(&mut token, "{byte:02x}").unwrap();
    }

    // Read binary ZIP responses without printing request headers, bodies or secrets.
    async fn backup(server: &Server, headers: &str, csrf: &str, expected: u16) {
        let body = format!("csrf={csrf}&confirm=full");
        let request = format!(
            "POST /owner/backup.zip HTTP/1.1\r\nHost: {}\r\n{headers}Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            server.addr,
            body.len()
        );
        let response = timeout(Duration::from_secs(5), async {
            let mut conn = TcpStream::connect(server.addr).await.unwrap();
            conn.write_all(request.as_bytes()).await.unwrap();
            let mut response = Vec::new();
            conn.read_to_end(&mut response).await.unwrap();
            response
        })
        .await
        .unwrap();
        assert!(response.starts_with(format!("HTTP/1.1 {expected} ").as_bytes()));
        if expected == 200 {
            let split = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            assert!(
                response[..split]
                    .windows(b"content-type: application/zip".len())
                    .any(|w| w == b"content-type: application/zip")
            );
            assert!(response[split + 4..].starts_with(b"PK\x03\x04"));
        }
    }

    let mapping = serde_json::json!({"csrf":csrf, "confirm":true, "release":"0".repeat(32),
        "revision":"1", "format":"EAN_8", "digits":"00000116", "package_ml":700})
    .to_string();
    let tasting = serde_json::json!({"csrf":csrf, "confirm":true, "bottle":"0".repeat(32),
        "draft":"00112233445546778899aabbccddeeff", "revision":"1", "date":"2024-02-29", "tags":[]})
    .to_string();
    let wish = serde_json::json!({"csrf":csrf, "confirm":true, "name":"Synthetic wish",
        "draft":"00112233445546778899aabbccddeeff", "priority":"normal", "links":[]})
    .to_string();
    for name in ["caskhead_phone", "caskhead_owner"] {
        let headers = format!(
            "{}Cookie: {name}={token}\r\nX-Caskhead-Csrf: {csrf}\r\n",
            server.origin()
        );
        for route in [
            "GET /owner",
            "GET /owner/collection",
            "GET /owner/dashboard",
            "GET /owner/print/0",
            "GET /owner/import",
            "GET /owner/infinity",
            "GET /owner/infinity/page/2",
            "GET /owner/infinity/00112233445546778899aabbccddeeff",
            "GET /owner/infinity/00112233445546778899aabbccddeeff/1/1/2",
            "GET /owner/flights",
            "GET /owner/flights/00112233445546778899aabbccddeeff",
            "GET /owner/flights/00112233445546778899aabbccddeeff/sheet",
            "GET /owner/flights/00112233445546778899aabbccddeeff/results",
            "GET /owner/tastings",
            "GET /owner/wishlist",
        ] {
            let denied = server.send(route, &headers, "", 401).await;
            assert!(!denied.contains("Synthetic private sample"));
            assert!(!denied.contains(csrf));
        }
        backup(&server, &headers, csrf, 401).await;
        for route in ["POST /owner/import/preview", "POST /owner/import/commit"] {
            server
                .request(route, &headers, "text/csv", "name\r\nSample\r\n", 401)
                .await;
        }
        for route in [
            "POST /owner/infinity",
            "POST /owner/flights",
            "POST /owner/flights/change",
        ] {
            server
                .request(route, &headers, "application/json", "{}", 401)
                .await;
        }
        server
            .request(
                "POST /owner/barcode",
                &headers,
                "application/json",
                &mapping,
                401,
            )
            .await;
        server
            .request(
                "POST /owner/tastings",
                &headers,
                "application/json",
                &tasting,
                401,
            )
            .await;
        server
            .request(
                "POST /owner/wishlist",
                &headers,
                "application/json",
                &wish,
                401,
            )
            .await;
    }

    let collection = server
        .send("GET /owner/collection", &owner_cookie, "", 200)
        .await;
    assert!(collection.contains("Synthetic private sample"));
    backup(
        &server,
        &format!("{}{owner_cookie}", server.origin()),
        csrf,
        200,
    )
    .await;
}

#[tokio::test]
async fn collection_is_private_escaped_and_paged() {
    legacy_ui!(collection_is_private_escaped_and_paged);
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
    assert!(empty.contains(r##"href="#results">Skip to results</a>"##));
    assert!(empty.contains(r#"id="results" tabindex="-1">Results · Page 1"#));
    assert!(!empty.contains(r##"href="#pages""##));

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
    for (page, number) in [(&first, 1), (&second, 2)] {
        let before_filters = page.split_once("<form").unwrap().0;
        assert!(before_filters.contains(r##"href="#results">Skip to results</a>"##));
        assert!(before_filters.contains(r##"href="#pages">Skip to page controls</a>"##));
        let (before_cards, after_cards) = page
            .split_once(r#"<ul class="cellar-grid" role="list">"#)
            .unwrap();
        let results = format!(r#"<p id="results" tabindex="-1">Results · Page {number}</p>"#);
        let toggle = r#"<label class="shelf-toggle"><input type="checkbox" id="shelf-view" autocomplete="off"> Shelf view</label>"#;
        let notice = r#"<p id="filter-reload" role="status" hidden>Filters changed while the photo dialog was open. <a href="/owner/collection">Reload the collection</a> to see current results.</p>"#;
        let layout = format!(
            "</div></details>\n<div class=\"cellar-results\">{results}{toggle}</div></div>\n{notice}"
        );
        let before_results = before_cards
            .strip_suffix(&layout)
            .expect("export controls, results and shelf toggle, then reload notice before cards");
        assert_eq!(page.matches(r#"id="shelf-view""#).count(), 1);
        assert_eq!(page.matches(r#"id="filter-reload""#).count(), 1);
        assert_eq!(
            before_results.matches("<fieldset").count(),
            before_results.matches("</fieldset>").count(),
            "results and shelf toggle should be outside fieldsets on page {number}"
        );
        assert!(
            after_cards.contains(r#"<nav id="pages" tabindex="-1" aria-label="Collection pages">"#)
        );
    }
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
async fn collection_card_identity_preserves_literal_whitespace_and_label_targets() {
    legacy_ui!(collection_card_identity_preserves_literal_whitespace_and_label_targets);
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    for (id, name, brand, location) in [
        (
            1_i64,
            "Rye  <Reserve>\nLine & two",
            "Brand  & <Co>\nSecond line",
            "Shelf  <A>\nUpper & lower",
        ),
        (2, "Other  <Release>\nLine", "Other & brand", "Shelf B"),
    ] {
        let release = id.to_be_bytes().repeat(2);
        let bottle = (id + 10).to_be_bytes().repeat(2);
        sqlx::query("INSERT INTO release(id, name, brand) VALUES(?, ?, ?)")
            .bind(&release)
            .bind(name)
            .bind(brand)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status, location) VALUES(?, ?, 700, 700, 'sealed', ?)")
            .bind(&bottle)
            .bind(&release)
            .bind(location)
            .execute(&pool)
            .await
            .unwrap();
    }
    pool.close().await;
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;

    for (name, brand, location, release_id, bottle_id) in [
        (
            "Rye  &lt;Reserve&gt;\nLine &amp; two",
            "Brand  &amp; &lt;Co&gt;\nSecond line",
            "Shelf  &lt;A&gt;\nUpper &amp; lower",
            "00000000000000010000000000000001",
            "000000000000000b000000000000000b",
        ),
        (
            "Other  &lt;Release&gt;\nLine",
            "Other &amp; brand",
            "Shelf B",
            "00000000000000020000000000000002",
            "000000000000000c000000000000000c",
        ),
    ] {
        let heading = format!(
            r#"<h2>{name}</h2><p>{brand}</p><p class="bottle-id">Release ID: {release_id}</p></div>"#
        );
        let (before, after) = page.split_once(&heading).expect("escaped identity in card");
        let index = before
            .rsplit_once(r#"<li class="bottle-card"><div id="release-"#)
            .expect("card release wrapper")
            .1
            .strip_suffix("\">")
            .expect("release wrapper ends at heading");
        let card = after.split_once("</li>").expect("card end").0;
        assert!(card.contains(&format!(
            r#"<div id="details-{index}"><p id="volume-{index}">Sealed · 700 of 700 mL remaining (100%)</p>"#
        )));
        let short = &bottle_id[26..];
        assert!(card.contains(&format!(r#"<summary id="bottle-ref-{index}">Bottle ID: …{short}</summary><p class="bottle-id">Bottle ID: {bottle_id}</p>"#)));
        assert!(card.contains(&format!(
            r#"<p id="location-{index}">Location: {location}</p>"#
        )));
        let button = format!(
            r#"id="another-{index}" aria-labelledby="another-{index} release-{index}" data-release="{release_id}" data-revision="1">Add another of this release</button>"#
        );
        assert_eq!(card.matches(&button).count(), 1);
        assert_eq!(page.matches(&format!(r#"id="release-{index}""#)).count(), 1);
        assert_eq!(page.matches(&format!(r#"id="another-{index}""#)).count(), 1);
    }
    assert!(!page.contains("<Reserve>"));
    assert!(!page.contains("<Co>"));
    assert!(!page.contains("<A>"));
}

#[tokio::test]
async fn collection_card_release_ids_distinguish_identical_labels() {
    legacy_ui!(collection_card_release_ids_distinguish_identical_labels);
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name, brand) VALUES
         (x'0000000000000000000000000000abcd', 'Twin <Rye>', 'A & B'),
         (x'0000000000000000000000000000fedc', 'Twin <Rye>', 'A & B');
         INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status, location) VALUES
         (zeroblob(16), x'0000000000000000000000000000fedc', 700, 700, 'sealed', 'Shelf'),
         (x'ffffffffffffffffffffffffffffffff', x'0000000000000000000000000000abcd', 700, 700, 'sealed', 'Shelf');",
    ).execute(&pool).await.unwrap();
    pool.close().await;
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_distinct_release_card_actions(&page);
}

fn assert_distinct_release_card_actions(page: &str) {
    let mut cards = page.split(r#"<li class="bottle-card">"#).skip(1);
    // The names tie, so the collection sorts the two cards by bottle ID.
    for (index, (release_id, bottle_id)) in [
        (
            "0000000000000000000000000000fedc",
            "00000000000000000000000000000000",
        ),
        (
            "0000000000000000000000000000abcd",
            "ffffffffffffffffffffffffffffffff",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let card = cards.next().unwrap().split_once("</li>").unwrap().0;
        assert!(card.starts_with(&format!(
            r#"<div id="release-{index}"><h2>Twin &lt;Rye&gt;</h2><p>A &amp; B</p><p class="bottle-id">Release ID: {release_id}</p></div>"#
        )), "card {index} should disambiguate its release after the brand");
        assert!(card.contains(&format!(
            r#"<p class="bottle-id">Bottle ID: {bottle_id}</p>"#
        )));
        assert_eq!(page.matches(&format!(r#"id="release-{index}""#)).count(), 1);
        for (action, data, label) in [
            ("another", "release", "Add another of this release"),
            ("barcode", "barcode", "Save barcode"),
            ("wish", "wish", "Add wish for this release"),
        ] {
            let attrs = format!(
                r#"id="{action}-{index}" aria-labelledby="{action}-{index} release-{index}" data-{data}="{release_id}" data-revision="1""#
            );
            let (_, after_attrs) = card
                .split_once(&attrs)
                .expect("action labels and targets its own release");
            let (_, caption) = after_attrs.split_once('>').unwrap();
            assert!(caption.starts_with(&format!("{label}</button>")));
            assert_eq!(
                page.matches(&format!(r#"id="{action}-{index}""#)).count(),
                1
            );
        }
    }
    assert!(cards.next().is_none());
}

#[tokio::test]
async fn private_filters_combine_persist_across_pages_and_clear() {
    legacy_ui!(private_filters_combine_persist_across_pages_and_clear);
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
    assert!(!first.contains("applied-filters"));
    let check_sort = |html: &str, expected: &str| {
        let (_, group) = html.split_once("<legend>Sort by</legend>").unwrap();
        let (group, _) = group.split_once("</fieldset>").unwrap();
        for (value, label) in [
            ("name", "Release name"),
            ("newest", "Newest purchase"),
            ("remaining", "Least remaining"),
        ] {
            let checked = if value == expected { " checked" } else { "" };
            assert!(group.contains(&format!(
                r#"<input type="radio" name="sort" value="{value}"{checked}> {label}</label>"#
            )));
        }
    };
    check_sort(&first, "name");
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
    assert_eq!(rendered_tag(&retained), "é".repeat(32));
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
    assert!(second.contains("499 of 750"));
    assert_eq!(rendered_tag(&second), "Gift");
    check_sort(&second, "remaining");
    assert_eq!(second.matches(r#"<li class="bottle-card">"#).count(), 1);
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
    assert!(empty.contains(r#"<li class="filter-chip">Search: "&gt;&lt;script&gt;</li>"#));
    let reset = serde_json::json!({"csrf":csrf,"clear":true}).to_string();
    server.filters(&headers, &reset, 303).await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(page.contains("499 of 750") && !page.contains("474 of 750"));
    assert!(!page.contains("applied-filters"));
    check_sort(&page, "name");
    input["sort"] = "newest".into();
    server.filters(&headers, &input.to_string(), 303).await;
    let newest = server.send("GET /owner/collection", &cookie, "", 200).await;
    check_sort(&newest, "newest");
    server
        .send("POST /owner/logout", &headers, &format!("csrf={csrf}"), 303)
        .await;
    server.filters(&headers, &body, 401).await;
}

fn rendered_tag(page: &str) -> &str {
    rendered_filter(page, "tag")
}

fn rendered_filter<'a>(page: &'a str, name: &str) -> &'a str {
    let marker = format!(r#"<textarea id="filter-{name}" name="{name}""#);
    let field = page.split_once(&marker).unwrap().1;
    let (attributes, contents) = field.split_once('>').unwrap();
    let limit = if name == "tag" { 64 } else { 512 };
    assert!(attributes.contains(&format!(r#"data-max-bytes="{limit}""#)));
    assert!(!attributes.contains("maxlength"));
    // HTML parsing drops one initial LF after the opening tag.
    contents
        .strip_prefix('\n')
        .unwrap()
        .split_once("</textarea>")
        .unwrap()
        .0
}

#[tokio::test]
async fn multiline_filters_roundtrip_match_current_fields_and_preserve_csv_on_invalid_drafts() {
    legacy_ui!(multiline_filters_roundtrip_match_current_fields_and_preserve_csv_on_invalid_drafts);
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,brand,type) VALUES
         (zeroblob(16),'Stone'||char(10)||'Mill','Actual','Small'||char(10)||'Batch'),
         (x'11111111111111111111111111111111','StoneMill','Joined','Small'||char(10)||'Batch'),
         (x'22222222222222222222222222222222','Stone'||char(10)||'Mill','Other','SmallBatch');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location) VALUES
         (zeroblob(16),zeroblob(16),750,701,'opened','Upper'||char(10)||'Shelf'),
         (x'11111111111111111111111111111111',x'11111111111111111111111111111111',750,702,'opened','Upper'||char(10)||'Shelf'),
         (x'22222222222222222222222222222222',x'22222222222222222222222222222222',750,703,'opened','Upper'||char(10)||'Shelf'),
         (x'33333333333333333333333333333333',zeroblob(16),750,704,'opened','UpperShelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    let cookie = server.login().await;
    let first = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&first);
    let headers = format!("{}{cookie}", server.origin());
    let mut filters = serde_json::json!({"csrf":csrf,"search":"Stone\nMill","kind":"Small\nBatch","location":"Upper\nShelf","tag":"","status":"opened","sort":"name","archived":false});
    server.filters(&headers, &filters.to_string(), 303).await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let check_selection = |page: &str| {
        for name in ["search", "kind", "location"] {
            assert_eq!(rendered_filter(page, name), filters[name].as_str().unwrap());
        }
        assert!(page.contains("701 of 750"));
        for excluded in ["702 of 750", "703 of 750", "704 of 750"] {
            assert!(!page.contains(excluded));
        }
    };
    check_selection(&page);
    let version = csv_filter_version(&page);
    let csv_headers =
        format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: {version}\r\n");
    let csv = server
        .send("GET /owner/export.csv", &csv_headers, "", 200)
        .await;
    let csv = csv.split_once("\r\n\r\n").unwrap().1.to_owned();
    assert!(
        csv.contains(",701,opened,")
            && !csv.contains(",702,opened,")
            && !csv.contains(",703,opened,")
            && !csv.contains(",704,opened,")
    );
    // Replace a JSON string's contents after serialization: these are single
    // backslash escapes on the wire, not JSON strings containing backslashes.
    for name in ["search", "kind", "location", "tag"] {
        for escape in [r"\ud800", r"\udc00"] {
            let mut draft = filters.clone();
            draft[name] = "WIRE_UNICODE".into();
            let wire = draft.to_string().replace("WIRE_UNICODE", escape);
            server.filters(&headers, &wire, 400).await;
            let retained = server.send("GET /owner/collection", &cookie, "", 200).await;
            check_selection(&retained);
            assert_eq!(rendered_tag(&retained), "");
            assert!(retained.contains(&format!("data-filter-version=\"{version}\"")));
            let after = server
                .send("GET /owner/export.csv", &csv_headers, "", 200)
                .await;
            assert_eq!(after.split_once("\r\n\r\n").unwrap().1, csv);
        }
    }
    for name in ["search", "kind", "location"] {
        for invalid in [
            "bad\rvalue".to_owned(),
            "bad\r\nvalue".to_owned(),
            "bad\0value".to_owned(),
            format!("{}\n", "é".repeat(256)),
            "\n \n".to_owned(),
        ] {
            let mut draft = filters.clone();
            draft[name] = invalid.into();
            server.filters(&headers, &draft.to_string(), 422).await;
            let retained = server.send("GET /owner/collection", &cookie, "", 200).await;
            check_selection(&retained);
            assert!(retained.contains(&format!("data-filter-version=\"{version}\"")));
            let after = server
                .send("GET /owner/export.csv", &csv_headers, "", 200)
                .await;
            assert_eq!(after.split_once("\r\n\r\n").unwrap().1, csv);
        }
    }
    let mut corrected = filters.clone();
    for name in ["search", "kind", "location", "tag"] {
        corrected[name] = "WIRE_UNICODE".into();
    }
    let wire = corrected
        .to_string()
        .replace("WIRE_UNICODE", r"\ud83d\ude00");
    server.filters(&headers, &wire, 303).await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    for name in ["search", "kind", "location", "tag"] {
        assert_eq!(rendered_filter(&page, name), "😀");
    }
    let at_limit = format!("\n{}\n", "é".repeat(255));
    assert_eq!(at_limit.len(), 512);
    for name in ["search", "kind", "location"] {
        let mut boundary = filters.clone();
        boundary[name] = at_limit.as_str().into();
        server.filters(&headers, &boundary.to_string(), 303).await;
        let page = server.send("GET /owner/collection", &cookie, "", 200).await;
        assert_eq!(rendered_filter(&page, name), at_limit);
    }
    for name in ["search", "kind", "location"] {
        filters[name] = "\n</textarea>&".into();
    }
    server.filters(&headers, &filters.to_string(), 303).await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    for name in ["search", "kind", "location"] {
        assert_eq!(rendered_filter(&page, name), "\n&lt;/textarea&gt;&amp;");
    }
}

#[tokio::test]
async fn multiline_tag_filter_matches_current_exact_tag_and_retains_selection() {
    legacy_ui!(multiline_tag_filter_matches_current_exact_tag_and_retains_selection);
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES
         (x'01010101010101010101010101010101','Line match'),
         (x'02020202020202020202020202020202','Joined match'),
         (x'03030303030303030303030303030303','Historical match');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
         SELECT id,id,750,750,'sealed' FROM release;
         INSERT INTO bottle_metadata SELECT id,revision FROM bottle;
         INSERT INTO bottle_tag SELECT bottle.id,bottle.revision,CASE name
             WHEN 'Joined match' THEN 'oakrye' ELSE 'oak' || char(10) || 'rye' END
             FROM bottle JOIN release ON bottle.release_id=release.id;",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let edit = serde_json::json!({"csrf":csrf,"confirm":true,"bottle":"03".repeat(16),
        "revision":"1","tags":["other"],"fields":[]});
    server
        .request(
            "POST /owner/metadata",
            &headers,
            "application/json",
            edit.to_string(),
            303,
        )
        .await;
    let mut filters = serde_json::json!({"csrf":csrf,"search":"","kind":"","location":"",
        "tag":"Oak\nRye","status":"","sort":"name","archived":false});
    server.filters(&headers, &filters.to_string(), 303).await;
    let selected = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(selected.contains("Line match"));
    assert!(!selected.contains("Joined match") && !selected.contains("Historical match"));
    assert_eq!(rendered_tag(&selected), "Oak\nRye");
    assert!(selected.contains(
        r#"<li class="filter-chip">Tag: Oak
Rye</li>"#
    ));

    let version = csv_filter_version(&selected);
    let export = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: {version}\r\n");
    let reply = server.send("GET /owner/export.csv", &export, "", 200).await;
    let csv = csv_body(&reply, "caskhead.csv");
    assert!(csv.contains(",Line match,"));
    assert!(!csv.contains(",Joined match,") && !csv.contains(",Historical match,"));

    // A rejected draft must not change the selection, its version or its export.
    for (field, bad) in [
        ("tag", "Oak\rRye".to_owned()),
        ("tag", "Oak\0Rye".to_owned()),
        ("tag", "é".repeat(33)),
        ("tag", "x".repeat(65)),
        ("search", "one\r\ntwo".to_owned()),
        ("search", "one\rtwo".to_owned()),
        ("kind", "one\r\ntwo".to_owned()),
        ("kind", "one\rtwo".to_owned()),
        ("location", "one\r\ntwo".to_owned()),
        ("location", "one\rtwo".to_owned()),
    ] {
        let mut invalid = filters.clone();
        invalid[field] = bad.into();
        server.filters(&headers, &invalid.to_string(), 422).await;
        let retained = server.send("GET /owner/collection", &cookie, "", 200).await;
        assert_eq!(rendered_tag(&retained), "Oak\nRye");
        assert!(retained.contains("Line match"));
        assert!(!retained.contains("Joined match") && !retained.contains("Historical match"));
        assert_eq!(csv_filter_version(&retained), version);
        let after = server.send("GET /owner/export.csv", &export, "", 200).await;
        assert_eq!(csv_body(&after, "caskhead.csv"), csv);
    }

    filters["tag"] = "OakRye".into();
    server.filters(&headers, &filters.to_string(), 303).await;
    let joined = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(joined.contains("Joined match"));
    assert!(!joined.contains("Line match") && !joined.contains("Historical match"));

    // HTML parsing discards the first LF immediately after a textarea start tag.
    // The extra LF is the safeguard; the next one is the selected value.
    filters["tag"] = "\nOak\n</textarea><script>&\"".into();
    server.filters(&headers, &filters.to_string(), 303).await;
    let escaped = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(
        rendered_tag(&escaped),
        "\nOak\n&lt;/textarea&gt;&lt;script&gt;&amp;\""
    );
}

#[tokio::test]
async fn collection_errors_offer_safe_recovery() {
    legacy_ui!(collection_errors_offer_safe_recovery);
    let server = Server::start().await;
    let cookie = server.login().await;
    server.send("GET /owner/collection/00", "", "", 401).await;
    for page in ["0", "01", "4294967296", "private-sample"] {
        let reply = server
            .send(&format!("GET /owner/collection/{page}"), &cookie, "", 400)
            .await;
        assert!(reply.contains("<h1>Invalid page number</h1>"));
        assert!(reply.contains(r#"<a href="/owner">Owner session</a>"#));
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
async fn backup_download_requires_confirmation_and_restores_private_history() {
    use axum::{body, http::Request};
    use caskhead::{
        application::{
            BottleChange, bottle, bottle_metadata, bottle_photo, change_bottle, set_bottle_photo,
        },
        domain::{BottleId, BottleMetadata, FieldValue},
        media::PhotoProcessor,
        storage,
    };
    use hyper::service::Service;
    use hyper_util::service::TowerToHyperService;
    const POST: &str = "POST /owner/backup.zip";
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let headers = format!("{}{cookie}", server.origin());
    assert!(page.contains("Download full backup") && page.contains("not encrypted"));
    assert!(!page.contains("data-native-recovery"));
    assert!(page.contains("/owner/backup.js") && page.contains("including archived bottles"));
    let script = server.send("GET /owner/backup.js", "", "", 200).await;
    assert!(script.contains("text/javascript") && !script.contains(csrf));
    let confirm = format!("csrf={csrf}&confirm=full");
    server.send(POST, &server.origin(), &confirm, 401).await;
    server.send(POST, &cookie, &confirm, 403).await;
    server.send("GET /owner/backup.zip", &cookie, "", 405).await;
    for bad in [
        format!("csrf={csrf}"),
        "csrf=wrong&confirm=full".into(),
        format!("{confirm}&confirm=full"),
    ] {
        server.send(POST, &headers, &bad, 403).await;
    }
    server.send(POST, &headers, &"x".repeat(129), 413).await;
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
        INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location)
        VALUES(zeroblob(16),zeroblob(16),700,700,'sealed','Private shelf'),
              (x'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',zeroblob(16),700,700,'sealed','Other shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let id = BottleId([0; 16]);
    let other = BottleId([0xaa; 16]);
    let metadata = BottleMetadata::new(
        vec!["gift".into(), "oak".into()],
        vec![
            ("Count".into(), FieldValue::Integer(0)),
            ("Note".into(), FieldValue::Text("燻製 🥃 café".into())),
            ("Signed".into(), FieldValue::Flag(false)),
        ],
    )
    .unwrap();
    let edit = serde_json::json!({
        "csrf": csrf, "confirm": true, "bottle": "0".repeat(32), "revision": "1",
        "tags": [" Gift ", "Oak"],
        "fields": [["Count", "integer", "0"], ["Note", "text", "燻製 🥃 café"],
                   ["Signed", "flag", "false"]]
    });
    server
        .request(
            "POST /owner/metadata",
            &headers,
            "application/json",
            edit.to_string(),
            303,
        )
        .await;
    let other_metadata = BottleMetadata::new(
        vec!["travel".into()],
        vec![
            ("Count".into(), FieldValue::Integer(7)),
            ("Note".into(), FieldValue::Text("別の購入".into())),
            ("Signed".into(), FieldValue::Flag(true)),
        ],
    )
    .unwrap();
    let other_edit = serde_json::json!({
        "csrf": csrf, "confirm": true, "bottle": "aa".repeat(16), "revision": "1",
        "tags": ["Travel"],
        "fields": [["Count", "integer", "7"], ["Note", "text", "別の購入"],
                   ["Signed", "flag", "true"]]
    });
    server
        .request(
            "POST /owner/metadata",
            &headers,
            "application/json",
            other_edit.to_string(),
            303,
        )
        .await;
    let mut png = Vec::new();
    let mut writer = png::Encoder::new(&mut png, 2, 1).write_header().unwrap();
    writer.write_image_data(&[1, 2]).unwrap();
    writer.finish().unwrap();
    let photo = PhotoProcessor::default().prepare(png).await.unwrap();
    let expected = photo.png().to_vec();
    set_bottle_photo(&pool, id, 2, photo).await.unwrap();
    // Clearing the current set must neither erase its history nor resurrect it on restore.
    let clear = serde_json::json!({
        "csrf": csrf, "confirm": true, "bottle": "0".repeat(32), "revision": "3",
        "tags": [], "fields": []
    });
    server
        .request(
            "POST /owner/metadata",
            &headers,
            "application/json",
            clear.to_string(),
            303,
        )
        .await;
    change_bottle(&pool, id, 4, BottleChange::Archive)
        .await
        .unwrap();
    let saved = bottle(&pool, id).await.unwrap();
    assert!(saved.archived);
    let session = cookie.strip_prefix("Cookie: ").unwrap().trim_end();
    let request = Request::post("/owner/backup.zip")
        .header("host", server.addr.to_string())
        .header("origin", format!("http://{}", server.addr))
        .header("cookie", session)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body::Body::from(confirm.clone()))
        .unwrap();
    let held = TowerToHyperService::new(server.router.clone())
        .call(request)
        .await
        .unwrap();
    assert_eq!(held.status(), 200);
    assert_eq!(held.headers()["content-type"], "application/zip");
    assert_eq!(
        held.headers()["content-disposition"],
        "attachment; filename=\"caskhead.zip\""
    );
    assert_eq!(held.headers()["cache-control"], "no-store");
    let size: usize = held.headers()["content-length"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    server.send(POST, &headers, &confirm, 429).await;
    let csv = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: 0\r\n");
    server.send("GET /owner/export.csv", &csv, "", 429).await;
    let bytes = body::to_bytes(held.into_body(), 2 << 20).await.unwrap();
    assert_eq!(size, bytes.len());
    for secret in [csrf, &server.launch, session.split_once('=').unwrap().1] {
        assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()));
    }
    let copies = tempfile::tempdir().unwrap();
    let zip = copies.path().join("private.zip");
    std::fs::write(&zip, bytes).unwrap();
    let stage = storage::restore_scratch(&zip, copies.path()).await.unwrap();
    let restored = storage::open(stage.path()).await.unwrap();
    restored.close().await;
    let restored = storage::open(stage.path()).await.unwrap();
    assert_eq!(bottle(&restored, id).await.unwrap(), saved);
    assert_eq!(
        bottle_metadata(&restored, id, 1).await.unwrap(),
        BottleMetadata::default()
    );
    assert_eq!(bottle_metadata(&restored, id, 2).await.unwrap(), metadata);
    assert_eq!(bottle_metadata(&restored, id, 3).await.unwrap(), metadata);
    for revision in [4, 5] {
        assert_eq!(
            bottle_metadata(&restored, id, revision).await.unwrap(),
            BottleMetadata::default()
        );
    }
    assert_eq!(
        bottle_metadata(&restored, other, 1).await.unwrap(),
        BottleMetadata::default()
    );
    assert_eq!(
        bottle_metadata(&restored, other, 2).await.unwrap(),
        other_metadata
    );
    assert_eq!(
        bottle_photo(&restored, id, 3).await.unwrap().unwrap(),
        expected
    );
    restored.close().await;
    let photo_path = std::fs::read_dir(server.dir.path().join("photos"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(photo_path, b"broken").unwrap();
    let failed = server.send(POST, &headers, &confirm, 500).await;
    assert!(!failed.contains("content-disposition") && !failed.contains("Private shelf"));
    assert_eq!(bottle(&pool, id).await.unwrap(), saved);
    pool.close().await;
}

fn csv_filter_version(page: &str) -> &str {
    page.split_once(r#"<fieldset id="csv" data-filter-version=""#)
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
}

fn csv_body<'a>(reply: &'a str, filename: &str) -> &'a str {
    let (head, csv) = reply.split_once("\r\n\r\n").unwrap();
    for expected in [
        "content-type: text/csv; charset=utf-8".to_string(),
        format!("content-disposition: attachment; filename=\"{filename}\""),
        format!("content-length: {}", csv.len()),
    ] {
        let name = expected.split_once(':').unwrap().0;
        let values: Vec<_> = head
            .lines()
            .filter(|line| line.split_once(':').is_some_and(|(key, _)| key == name))
            .collect();
        assert_eq!(values, [expected.as_str()]);
    }
    csv
}

#[tokio::test]
async fn csv_download_rejects_stale_raw_after_filters_return_to_original() {
    legacy_ui!(csv_download_rejects_stale_raw_after_filters_return_to_original);
    const GET: &str = "GET /owner/export.csv";
    const RAW: &str = "X-Caskhead-Csv: raw-confirmed\r\n";
    const FIRST: &str = "00000000-0000-0000-0000-000000000001";
    const SECOND: &str = "00000000-0000-0000-0000-000000000002";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,notes) VALUES(zeroblob(16),'=Sample','Private memo');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location) VALUES
         (X'00000000000000000000000000000001',zeroblob(16),750,750,'sealed','Private shelf'),
         (X'00000000000000000000000000000002',zeroblob(16),750,750,'sealed','Private shelf'),
         (X'00000000000000000000000000000003',zeroblob(16),750,750,'sealed','Other shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let headers = format!("{}{cookie}", server.origin());
    let auth = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\n");
    let original = serde_json::json!({"csrf":csrf,"search":"","kind":"","location":"Private shelf","tag":"","status":"","sort":"name","archived":false});
    let mut changed = original.clone();
    changed["location"] = "Other shelf".into();
    let original = original.to_string();
    server.filters(&headers, &original, 303).await;
    let first_tab = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(rendered_filter(&first_tab, "location"), "Private shelf");
    let stale_version = csv_filter_version(&first_tab);

    // A second tab shares the session but must not revive the first tab's consent.
    server.filters(&headers, &changed.to_string(), 303).await;
    let other_tab = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(rendered_filter(&other_tab, "location"), "Other shelf");
    server.filters(&headers, &original, 303).await;
    let stale = server
        .send(
            GET,
            &format!("{auth}X-Caskhead-Filters: {stale_version}\r\n{RAW}"),
            "",
            409,
        )
        .await;
    let (head, body) = stale.split_once("\r\n\r\n").unwrap();
    let head = head.to_ascii_lowercase();
    assert!(!head.contains("text/csv") && !head.contains("content-disposition:"));
    assert!(!body.contains("bottle_id,release_id"));
    for private in [
        "=Sample",
        "Private memo",
        "Private shelf",
        "Other shelf",
        FIRST,
        SECOND,
        csrf,
    ] {
        assert!(!stale.contains(private));
    }

    let current = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(rendered_filter(&current, "location"), "Private shelf");
    let version = csv_filter_version(&current);
    assert_ne!(version, stale_version);
    let active = format!("{auth}X-Caskhead-Filters: {version}\r\n");
    let safe_reply = server.send(GET, &active, "", 200).await;
    let raw_reply = server.send(GET, &format!("{active}{RAW}"), "", 200).await;
    let safe = csv_body(&safe_reply, "caskhead.csv");
    let raw = csv_body(&raw_reply, "caskhead-raw.csv");
    for (csv, name) in [(safe, "'=Sample"), (raw, "=Sample")] {
        let mut reader = csv::Reader::from_reader(csv.as_bytes());
        let mut rows = reader.records();
        for id in [FIRST, SECOND] {
            let row = rows.next().unwrap().unwrap();
            assert_eq!((&row[0], &row[3]), (id, name));
        }
        assert!(rows.next().is_none());
    }
}

#[tokio::test]
async fn csv_download_matches_applied_filters_across_pages() {
    legacy_ui!(csv_download_matches_applied_filters_across_pages);
    const GET: &str = "GET /owner/export.csv";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,notes) VALUES(zeroblob(16),'=Sample','Private memo');
         WITH RECURSIVE nums(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM nums WHERE n<28)
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location,archive_at)
         SELECT CAST(printf('%016d',n) AS BLOB),zeroblob(16),750,500-n,'opened',
         CASE WHEN n=28 THEN 'Other' ELSE 'Shelf' END,CASE WHEN n=27 THEN CURRENT_TIMESTAMP END FROM nums;",
    ).execute(&pool).await.unwrap();
    pool.close().await;
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let auth = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\n");
    let initial = format!("{auth}X-Caskhead-Filters: 0\r\n");
    server.send(GET, "", "", 401).await;
    server.send(GET, &cookie, "", 403).await;
    server.send(GET, &auth, "", 400).await;
    for extra in [
        "X-Caskhead-Filters: 0",
        "X-Caskhead-Csv: raw",
        "X-Caskhead-Csv: raw-confirmed\r\nX-Caskhead-Csv: raw-confirmed",
    ] {
        server
            .send(GET, &format!("{initial}{extra}\r\n"), "", 400)
            .await;
    }
    let headers = format!("{}{cookie}", server.origin());
    let mut filters = serde_json::json!({"csrf":csrf,"search":"Sample","kind":"","location":"Shelf","tag":"","status":"opened","sort":"remaining","archived":false});
    server.filters(&headers, &filters.to_string(), 303).await;
    let stale = server.send(GET, &initial, "", 409).await;
    assert!(!stale.contains("Private memo"));
    let first = server.send("GET /owner/collection", &cookie, "", 200).await;
    let second = server
        .send("GET /owner/collection/2", &cookie, "", 200)
        .await;
    let summary = concat!(
        r#"<ul class="applied-filters" role="list" aria-labelledby="applied-filters-label">"#,
        r#"<li class="filter-chip">Search: Sample</li>"#,
        r#"<li class="filter-chip">Location: Shelf</li>"#,
        r#"<li class="filter-chip">Status: Opened</li>"#,
        r#"<li class="filter-chip">Sort: Least remaining</li></ul>"#,
    );
    assert!(first.contains(summary) && second.contains(summary));
    assert!(first.contains("474 of 750") && !first.contains("499 of 750"));
    assert!(second.contains("499 of 750") && !second.contains("474 of 750"));
    assert!(second.contains("Download CSV") && second.contains("all matching bottles"));
    assert!(second.contains("Never open raw CSV in a spreadsheet"));
    let version = csv_filter_version(&second);
    assert_eq!(version, "1");
    let active = format!("{auth}X-Caskhead-Filters: {version}\r\n");
    let reply = server.send(GET, &active, "", 200).await;
    let csv = csv_body(&reply, "caskhead.csv");
    assert!(!reply.contains(csrf) && !csv.contains("Other"));
    assert!(csv.starts_with("bottle_id,release_id,") && csv.ends_with("\r\n"));
    assert_eq!(csv.matches(",'=Sample,").count(), 26);
    assert!(csv.lines().nth(1).unwrap().contains(",474,opened,"));
    assert!(csv.lines().last().unwrap().contains(",499,opened,"));
    filters["archived"] = true.into();
    server.filters(&headers, &filters.to_string(), 303).await;
    let active = format!("{auth}X-Caskhead-Filters: 2\r\n");
    let raw = format!("{active}X-Caskhead-Csv: raw-confirmed\r\n");
    let raw_reply = server.send(GET, &raw, "", 200).await;
    let safe_reply = server.send(GET, &active, "", 200).await;
    let raw_csv = csv_body(&raw_reply, "caskhead-raw.csv");
    let safe_csv = csv_body(&safe_reply, "caskhead.csv");
    for reply in [&raw_reply, &safe_reply] {
        assert!(!reply.contains(csrf) && !reply.contains("Other"));
    }
    assert_eq!(raw_csv.matches(",=Sample,").count(), 27);
    assert_eq!(safe_csv.matches(",'=Sample,").count(), 27);
    assert_eq!(safe_csv, raw_csv.replace(",=Sample,", ",'=Sample,"));
    filters["location"] = "Missing".into();
    server.filters(&headers, &filters.to_string(), 303).await;
    let empty = server
        .send(GET, &format!("{auth}X-Caskhead-Filters: 3\r\n"), "", 200)
        .await;
    let csv = csv_body(&empty, "caskhead.csv");
    assert_eq!(
        csv,
        concat!(
            "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,",
            "abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,",
            "currency,location,tags,notes\r\n",
        )
    );
}

#[tokio::test]
async fn csv_download_holds_slot_until_response_dropped_and_streams_multiple_chunks() {
    use axum::{body, http::Request};
    use hyper::service::Service;
    use hyper_util::service::TowerToHyperService;
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,notes) VALUES(zeroblob(16),'Large',printf('%04000d',1));
         WITH RECURSIVE nums(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM nums WHERE n<40)
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
         SELECT CAST(printf('%016d',n) AS BLOB),zeroblob(16),750,750,'sealed' FROM nums;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut expected = Vec::new();
    caskhead::application::export_csv(
        &pool,
        &Default::default(),
        Default::default(),
        &mut expected,
    )
    .await
    .unwrap();
    pool.close().await;
    assert!(expected.len() > 128 * 1024);
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let auth = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: 0\r\n");
    let request = Request::get("/owner/export.csv")
        .header("host", server.addr.to_string())
        .header(
            "cookie",
            cookie.strip_prefix("Cookie: ").unwrap().trim_end(),
        )
        .header("x-caskhead-csrf", csrf)
        .header("x-caskhead-filters", "0")
        .body(body::Body::empty())
        .unwrap();
    let held = TowerToHyperService::new(server.router.clone())
        .call(request)
        .await
        .unwrap();
    assert_eq!(held.status(), 200);
    server.send("GET /owner/export.csv", &auth, "", 429).await;
    drop(held);
    let reply = server.send("GET /owner/export.csv", &auth, "", 200).await;
    assert!(reply.split_once("\r\n\r\n").unwrap().1.as_bytes() == expected);
}

#[tokio::test]
async fn csv_download_rechecks_access_and_filters_after_snapshot() {
    for logout in [true, false] {
        let (server, started, resume) = paused_collection().await;
        let cookie = server.login().await;
        let page = server.send("GET /owner", &cookie, "", 200).await;
        let csrf = csrf_value(&page);
        let auth = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: 0\r\n");
        let read = server.send(
            "GET /owner/export.csv",
            &auth,
            "",
            if logout { 401 } else { 409 },
        );
        let change = async {
            timeout(Duration::from_secs(3), started.notified())
                .await
                .unwrap();
            server.send("GET /owner/export.csv", &auth, "", 429).await;
            let headers = format!("{}{cookie}", server.origin());
            if logout {
                server
                    .send("POST /owner/logout", &headers, &format!("csrf={csrf}"), 303)
                    .await;
            } else {
                server
                    .filters(
                        &headers,
                        &serde_json::json!({"csrf":csrf,"clear":true}).to_string(),
                        303,
                    )
                    .await;
            }
            resume.notify_one();
        };
        let (reply, ()) = tokio::join!(read, change);
        assert!(!reply.contains("Private sample") && !reply.contains("bottle_id"));
    }
}

#[tokio::test]
async fn collection_timeout_offers_safe_recovery() {
    legacy_ui!(collection_timeout_offers_safe_recovery);
    let (server, _, resume) = paused_collection().await;
    let cookie = server.login().await;
    let reply = server
        .send("GET /owner/collection/1", &cookie, "", 408)
        .await;
    assert!(reply.contains("<h1>Collection timed out</h1>"));
    assert!(reply.contains(r#"<a href="/owner">Owner session</a>"#));
    assert!(reply.contains("href=\"/owner/collection\""));
    assert!(reply.contains("href=\"/owner\""));
    assert!(!reply.contains("Private sample") && !reply.contains("csrf"));
    resume.notify_one();
    let recovered = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(recovered.contains("Private sample"));
}

#[tokio::test]
async fn logout_during_collection_read_withholds_results() {
    legacy_ui!(logout_during_collection_read_withholds_results);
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

fn assert_entry_currency_choices(page: &str) {
    let (_, select) = page.split_once(r#"id="entry-currency">"#).unwrap();
    let (options, _) = select.split_once("</select>").unwrap();
    assert!(options.starts_with(r#"<option value="">Unknown</option>"#));
    assert!(!options.contains("{currencies}"));
    for code in ["JPY", "USD", "CLF"] {
        assert!(options.contains(&format!("<option>{code}</option>")));
    }
}

#[tokio::test]
async fn browser_navigation_keeps_the_owner_session_link() {
    legacy_ui!(browser_navigation_keeps_the_owner_session_link);
    let server = Server::start().await;
    let cookie = server.login().await;
    for path in [
        "/owner/new",
        "/owner/dashboard",
        "/owner/import",
        "/owner/flights",
        "/owner/infinity",
        "/owner/sets",
    ] {
        let html = server.send(&format!("GET {path}"), &cookie, "", 200).await;
        assert!(
            html.contains(r#"<a href="/owner">Owner session</a>"#),
            "{path}"
        );
        assert!(
            !html.contains(r#"<a href="/owner">Desktop settings</a>"#),
            "{path}"
        );
    }
}

#[tokio::test]
async fn add_sealed_bottle_requires_confirmation_and_saves_once() {
    legacy_ui!(add_sealed_bottle_requires_confirmation_and_saves_once);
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
    assert_entry_currency_choices(&form);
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
    legacy_ui!(another_bottle_uses_only_the_reviewed_release_once);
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
    assert_entry_currency_choices(&page);
    assert!(page.contains(&format!(
        r#"<div id="release-0"><h2>&lt;Rye&gt;</h2><p>A &amp; B</p><p class="bottle-id">Release ID: {ID}</p></div>"#
    )));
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
    assert!(!retired.contains("data-shared=") && !retired.contains("/owner/release.js"));
    entry["revision"] = "3".into();
    server
        .request(POST, &headers, JSON, &entry.to_string(), 409)
        .await;
    pool.close().await;
}

async fn entry_counts(pool: &sqlx::SqlitePool) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM bottle),
                (SELECT count(*) FROM bottle_history)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn entry_kind_persists_only_for_the_new_release() {
    use serde_json::json;
    const POST: &str = "POST /owner/new";
    const JSON: &str = "application/json";
    const RELEASE: &str = "00000000000040008000000000000001";
    const FIRST: &str = "00000000000040008000000000000002";
    const SECOND: &str = "00000000000040008000000000000003";
    const KIND: &str = "Single malt";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let form = server.send("GET /owner/new", &cookie, "", 200).await;
    let csrf = csrf_value(&form);
    let mut entry = json!({"csrf":csrf,"confirm":true,"draft":format!("{RELEASE}{FIRST}"),
        "name":"Synthetic release","brand":"","capacity_ml":700,"location":"First",
        "kind":"Single\u{001b} malt"});
    server
        .request(POST, &headers, JSON, entry.to_string(), 422)
        .await;
    assert_eq!(entry_counts(&pool).await, (0, 0, 0));

    entry["kind"] = KIND.into();
    server
        .request(POST, &headers, JSON, entry.to_string(), 303)
        .await;
    let saved = || {
        sqlx::query_as::<_, (Option<String>, i64, i64, Option<String>)>(
            "SELECT r.type, r.revision, b.revision, b.location FROM release r
             JOIN bottle b ON b.release_id=r.id WHERE lower(hex(r.id))=? AND lower(hex(b.id))=?",
        )
        .bind(RELEASE)
        .bind(FIRST)
        .fetch_one(&pool)
    };
    let expected = (Some(KIND.to_owned()), 1, 1, Some("First".to_owned()));
    assert_eq!(entry_counts(&pool).await, (1, 1, 0));
    assert_eq!(saved().await.unwrap(), expected);

    let mut another = json!({"csrf":csrf,"confirm":true,"draft":SECOND,"release":RELEASE,
        "revision":"1","capacity_ml":500,"location":"Second","kind":"Rye"});
    server
        .request(POST, &headers, JSON, another.to_string(), 400)
        .await;
    assert_eq!(entry_counts(&pool).await, (1, 1, 0));
    assert_eq!(saved().await.unwrap(), expected);

    another.as_object_mut().unwrap().remove("kind");
    server
        .request(POST, &headers, JSON, another.to_string(), 303)
        .await;
    assert_eq!(entry_counts(&pool).await, (1, 2, 0));
    assert_eq!(saved().await.unwrap(), expected);
    pool.close().await;
}

#[tokio::test]
async fn entry_purchase_details_persist_without_replay_or_exposure() {
    legacy_ui!(entry_purchase_details_persist_without_replay_or_exposure);
    use serde_json::{Value, json};
    const POST: &str = "POST /owner/new";
    const JSON: &str = "application/json";
    const RELEASE: &str = "4216a803f80e46b18b70f45356a22103";
    const FIRST: &str = "00000000000040008000000000000001";
    const PRICE: &str = "9007199254740993"; // Exact even above JavaScript's safe integer range.
    const MAX: &str = "9223372036854775807";
    const DATE: &str = "2024-02-29";
    const OTHER_DATE: &str = "2000-02-29";
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let mut server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let form = server.send("GET /owner/new", &cookie, "", 200).await;
    let csrf = csrf_value(&form);
    let mut first = json!({"csrf":csrf,"confirm":true,"draft":format!("{RELEASE}{FIRST}"),
        "name":"Private entry sample","brand":"","capacity_ml":700,"location":"First",
        "purchase_date":DATE,"cost_minor":PRICE,"currency":"USD"});
    let selected = |n, location| {
        json!({"csrf":csrf,"confirm":true,"release":RELEASE,
        "revision":"1","draft":format!("0000000000004000800000000000000{n}"),
        "capacity_ml":500,"location":location})
    };
    let mut zero = selected(2, "Second");
    zero["purchase_date"] = OTHER_DATE.into();
    zero["cost_minor"] = "0".into();
    zero["currency"] = "JPY".into();
    let omitted = selected(3, "Third");
    let mut null = selected(4, "Fourth");
    for field in ["purchase_date", "cost_minor", "currency"] {
        null[field] = Value::Null;
    }
    let mut maximum = selected(5, "Fifth");
    maximum["cost_minor"] = MAX.into();
    maximum["currency"] = "EUR".into();
    let assert_private = |reply: &str| {
        for value in [DATE, OTHER_DATE, PRICE] {
            assert!(!reply.contains(value));
        }
    };
    let assert_no_purchase_data = |reply: &str| {
        assert_private(reply);
        assert!(!reply.contains(MAX));
    };
    for draft in [&first, &zero, &omitted, &null, &maximum] {
        let body = draft.to_string();
        let saved = server.request(POST, &headers, JSON, &body, 303).await;
        assert!(saved.contains("location: /owner/collection\r\n"));
        assert_no_purchase_data(&saved);
        assert_no_purchase_data(&server.request(POST, &headers, JSON, body, 409).await);
    }
    for (route, cookie, status) in [
        ("GET /owner/collection", cookie.as_str(), 200),
        ("GET /owner/new", cookie.as_str(), 200),
        ("GET /owner/new", "", 401),
    ] {
        assert_no_purchase_data(&server.send(route, cookie, "", status).await);
    }
    // The static price helper includes MAX as a validation bound, not private data.
    for (path, editor) in [
        ("new", include_str!("../src/web/owner/entry.js")),
        (
            "acquisition",
            include_str!("../src/web/owner/acquisition.js"),
        ),
        ("wish", include_str!("../src/web/owner/wish.js")),
        ("wishlist", include_str!("../src/web/owner/wishlist.js")),
        ("convert", include_str!("../src/web/owner/convert.js")),
    ] {
        let script = server
            .send(&format!("GET /owner/{path}.js"), "", "", 200)
            .await;
        assert_private(&script);
        assert_eq!(
            script.split_once("\r\n\r\n").unwrap().1,
            format!("{}\n{editor}", include_str!("../src/web/price.js")),
            "{path}"
        );
    }
    let read = format!(
        "X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {FIRST}\r\nX-Caskhead-Revision: 1\r\n"
    );
    assert_no_purchase_data(&server.send("GET /owner/acquisition", &read, "", 401).await);

    pool.close().await;
    let dir = std::mem::replace(&mut server.dir, tempfile::tempdir().unwrap());
    drop(server);
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_no_purchase_data(&page);
    let headers = format!("{}{cookie}", server.origin());
    for draft in [&mut first, &mut zero] {
        draft["csrf"] = csrf_value(&page).into();
        server
            .request(POST, &headers, JSON, draft.to_string(), 409)
            .await;
    }
    assert_eq!(entry_counts(&pool).await, (1, 5, 0));
    let rows: Vec<(Option<String>, Option<i64>, Option<String>)> = sqlx::query_as(
        "SELECT b.purchase_date,b.cost_minor,b.currency FROM bottle b JOIN release r
         ON b.release_id=r.id WHERE r.name='Private entry sample' AND r.revision=1
         AND b.revision=1 AND b.status='sealed' AND b.remaining_ml=b.capacity_ml ORDER BY b.id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            (
                Some(DATE.into()),
                Some(9_007_199_254_740_993),
                Some("USD".into())
            ),
            (Some(OTHER_DATE.into()), Some(0), Some("JPY".into())),
            (None, None, None),
            (None, None, None),
            (None, Some(i64::MAX), Some("EUR".into())),
        ]
    );
    pool.close().await;
}

#[tokio::test]
async fn entry_purchase_details_reject_invalid_and_malformed_without_writes() {
    use serde_json::{Value, json};
    const POST: &str = "POST /owner/new";
    const JSON: &str = "application/json";
    const MAX: &str = "9223372036854775807";
    const DATE: &str = "2024-02-29";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::query("INSERT INTO release(id,name) VALUES(zeroblob(16),'Existing')")
        .execute(&pool)
        .await
        .unwrap();
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let form = server.send("GET /owner/new", &cookie, "", 200).await;
    let csrf = csrf_value(&form);
    for existing in [false, true] {
        let mut entry = json!({"csrf":csrf,"confirm":true,"location":"","capacity_ml":700,
            "purchase_date":DATE,"cost_minor":MAX,"currency":"USD"});
        let draft = "00000000000040008000000000000001";
        entry["draft"] = if existing {
            draft.into()
        } else {
            draft.repeat(2).into()
        };
        if existing {
            entry["release"] = "0".repeat(32).into();
            entry["revision"] = "1".into();
        } else {
            entry["name"] = "New".into();
            entry["brand"] = "".into();
        }
        for (field, value, status) in [
            ("purchase_date", json!("2023-02-29"), 422),
            ("purchase_date", json!("2024-2-29"), 422),
            ("purchase_date", json!(""), 422),
            ("purchase_date", json!(20240229), 400),
            ("cost_minor", json!(0), 400),
            ("cost_minor", Value::Null, 422),
            ("cost_minor", json!(""), 422),
            ("cost_minor", json!("-1"), 422),
            ("cost_minor", json!("-0"), 422),
            ("cost_minor", json!("01"), 422),
            ("cost_minor", json!("+1"), 422),
            ("cost_minor", json!(" 1"), 422),
            ("cost_minor", json!("9223372036854775808"), 422),
            ("currency", json!(false), 400),
            ("currency", Value::Null, 422),
            ("currency", json!(""), 422),
            ("currency", json!("usd"), 422),
            ("currency", json!("ZZZ"), 422),
        ] {
            let mut bad = entry.clone();
            bad[field] = value;
            let reply = server
                .request(POST, &headers, JSON, bad.to_string(), status)
                .await;
            assert!(!reply.contains(csrf) && !reply.contains(MAX) && !reply.contains(DATE));
        }
        for field in ["cost_minor", "currency"] {
            let mut unpaired = entry.clone();
            unpaired.as_object_mut().unwrap().remove(field);
            server
                .request(POST, &headers, JSON, unpaired.to_string(), 422)
                .await;
        }
        for field in ["purchase_date", "cost_minor", "currency"] {
            let mut null = entry.clone();
            null[field] = Value::Null;
            let duplicate = null
                .to_string()
                .replacen('{', &format!(r#"{{"{field}":null,"#), 1);
            server.request(POST, &headers, JSON, duplicate, 400).await;
        }
        assert_eq!(entry_counts(&pool).await, (1, 0, 0));
        assert_eq!(
            sqlx::query_as::<_, (String, i64)>("SELECT name,revision FROM release")
                .fetch_one(&pool)
                .await
                .unwrap(),
            ("Existing".into(), 1)
        );
    }
    pool.close().await;
}

#[tokio::test]
async fn entry_text_rejects_nul_without_writes_and_roundtrips_at_byte_limit() {
    legacy_ui!(entry_text_rejects_nul_without_writes_and_roundtrips_at_byte_limit);
    use serde_json::json;
    const POST: &str = "POST /owner/new";
    const JSON: &str = "application/json";
    const RELEASE: &str = "00000000000040008000000000000001";
    const FIRST: &str = "00000000000040008000000000000002";
    const SECOND: &str = "00000000000040008000000000000003";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let form = server.send("GET /owner/new", &cookie, "", 200).await;
    let csrf = csrf_value(&form);
    let name = "🥃".repeat(128);
    let brand = "🍒".repeat(128);
    let first = "📍".repeat(128);
    let second = "🌍".repeat(128);
    for text in [&name, &brand, &first, &second] {
        assert_eq!(text.len(), 512);
    }

    let read_text = || {
        sqlx::query_as::<_, (String, Option<String>, Option<String>, i64)>(
            "SELECT r.name, r.brand, b.location, r.revision FROM bottle b
             JOIN release r ON r.id=b.release_id ORDER BY b.id",
        )
        .fetch_all(&pool)
    };
    let mut expected_text = Vec::new();
    let mut counts = (0, 0, 0);
    for (entry, fields, location) in [
        (
            json!({"csrf":csrf,"confirm":true,"draft":format!("{RELEASE}{FIRST}"),
                "capacity_ml":700,"name":name,"brand":brand,"location":first}),
            &["name", "brand", "location"][..],
            first,
        ),
        (
            json!({"csrf":csrf,"confirm":true,"draft":SECOND,"release":RELEASE,
                "revision":"1","capacity_ml":700,"location":second}),
            &["location"][..],
            second,
        ),
    ] {
        for &field in fields {
            let mut invalid = entry.clone();
            // Only the embedded NUL makes this short, single-line value invalid.
            invalid[field] = json!("Before\0after");
            server
                .request(POST, &headers, JSON, invalid.to_string(), 422)
                .await;
            assert_eq!(entry_counts(&pool).await, counts, "{field}");
            assert_eq!(read_text().await.unwrap(), expected_text, "{field}");
        }
        let saved = server
            .request(POST, &headers, JSON, entry.to_string(), 303)
            .await;
        assert!(saved.contains("location: /owner/collection\r\n"));
        counts = (1, counts.1 + 1, 0);
        expected_text.push((name.clone(), Some(brand.clone()), Some(location), 1));
        assert_eq!(entry_counts(&pool).await, counts);
        assert_eq!(read_text().await.unwrap(), expected_text);
    }
    pool.close().await;
}

#[tokio::test]
async fn archive_and_restore_one_purchase_require_a_current_confirmation() {
    legacy_ui!(archive_and_restore_one_purchase_require_a_current_confirmation);
    const POST: &str = "POST /owner/archive";
    const JSON: &str = "application/json";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location,revision) VALUES
         (zeroblob(16),zeroblob(16),700,300,'opened','First',9007199254740993),
         (x'ffffffffffffffffffffffffffffffff',zeroblob(16),500,500,'sealed','Second',1);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    assert_eq!(page.matches("Archive bottle</button>").count(), 2);
    assert!(page.contains(r#"data-archive="00000000000000000000000000000000" data-revision="9007199254740993" data-action="archive""#));
    assert!(
        page.contains(r#"aria-labelledby="archive-0 release-0 volume-0 bottle-ref-0 location-0""#)
    );
    assert!(page.contains("/owner/archive.js") && page.contains("Include archived bottles"));
    let script = server.send("GET /owner/archive.js", "", "", 200).await;
    assert!(script.contains("text/javascript") && !script.contains(csrf));
    let mut edit = serde_json::json!({"csrf":csrf,"confirm":true,"bottle":"0".repeat(32),"revision":"9007199254740993","action":"archive"});
    let body = edit.to_string();
    server
        .request(POST, &server.origin(), JSON, &body, 401)
        .await;
    server.request(POST, &cookie, JSON, &body, 403).await;
    server.send(POST, &headers, &body, 415).await;
    server
        .request(POST, &headers, JSON, " ".repeat(1025), 413)
        .await;
    for (field, value, status) in [
        ("csrf", "wrong".into(), 403),
        ("confirm", false.into(), 422),
        ("revision", "9007199254740992".into(), 409),
        ("revision", "01".into(), 422),
        ("bottle", "a".repeat(32).into(), 404),
        ("action", "restore".into(), 422),
        ("action", "delete".into(), 400),
        ("action", serde_json::json!({"archive":null}), 400),
        ("release", "0".repeat(32).into(), 400),
    ] {
        let mut bad = edit.clone();
        bad[field] = value;
        server
            .request(POST, &headers, JSON, bad.to_string(), status)
            .await;
    }
    let saved = server.request(POST, &headers, JSON, &body, 303).await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    server.request(POST, &headers, JSON, &body, 409).await;
    let active = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(!active.contains("Location: First") && active.contains("Location: Second"));
    let filters = serde_json::json!({"csrf":csrf,"search":"","kind":"","location":"First","tag":"","status":"","sort":"name","archived":true});
    server.filters(&headers, &filters.to_string(), 303).await;
    let archived = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(archived.contains("Archived · Opened · 300 of 700 mL"));
    assert!(archived.contains("Restore bottle</button>") && archived.contains("/owner/archive.js"));
    assert!(archived.contains(r#"data-revision="9007199254740994" data-action="restore""#));
    edit["revision"] = "9007199254740994".into();
    server
        .request(POST, &headers, JSON, edit.to_string(), 409)
        .await;
    edit["action"] = "restore".into();
    server
        .request(POST, &headers, JSON, edit.to_string(), 303)
        .await;
    server
        .request(POST, &headers, JSON, edit.to_string(), 409)
        .await;
    let restored = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(restored.contains("Edit contents</button>") && !restored.contains("Archived ·"));
    let rows: Vec<(i64, i64, bool)> = sqlx::query_as(
        "SELECT revision,remaining_ml,archive_at IS NOT NULL FROM bottle ORDER BY location",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows, [(9007199254740995, 300, false), (1, 500, false)]);
    pool.close().await;
}

#[tokio::test]
async fn tasting_uses_reviewed_bottle_and_draft_once() {
    legacy_ui!(tasting_uses_reviewed_bottle_and_draft_once);
    use serde_json::{Value, json};

    const POST: &str = "POST /owner/tastings";
    const MIME: &str = "application/json";
    let server = Server::start().await;
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let empty = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(!empty.contains("tasting-editor") && !empty.contains("/owner/tasting.js"));
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample Rye');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location,revision,archive_at) VALUES
         (zeroblob(16),zeroblob(16),700,300,'opened','First',9007199254740993,NULL),
         (x'eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee',zeroblob(16),500,0,'finished','Second',1,NULL),
         (x'ffffffffffffffffffffffffffffffff',zeroblob(16),750,750,'sealed','Archived',1,CURRENT_TIMESTAMP);",
    )
    .execute(&pool)
    .await
    .unwrap();
    server.filters(&headers, &json!({"csrf":csrf_value(&empty),"search":"","kind":"","location":"","tag":"","status":"","sort":"name","archived":true}).to_string(), 303).await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    assert!(page.contains("tasting-editor") && page.contains("/owner/tasting.js"));
    assert!(
        page.contains(r#"aria-labelledby="tasting-0 release-0 volume-0 bottle-ref-0 location-0""#)
    );
    assert!(page.contains("Location: Archived"));
    assert_eq!(page.matches("data-tasting=").count(), 2);
    let draft = |bottle, revision| {
        let prefix = format!(r#"data-tasting="{bottle}" data-revision="{revision}" data-draft=""#);
        let (_, rest) = page.split_once(&prefix).unwrap();
        let (id, _) = rest.split_once('"').unwrap();
        assert_eq!(id.len(), 32);
        assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(&id[12..13], "4");
        assert!(matches!(&id[16..17], "8" | "9" | "a" | "b"));
        id
    };
    let bottle = "0".repeat(32);
    let draft_id = draft(bottle.as_str(), "9007199254740993");
    let second_id = draft("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", "1");
    assert_ne!(draft_id, second_id);
    let script = server.send("GET /owner/tasting.js", "", "", 200).await;
    assert!(script.contains("text/javascript") && !script.contains(csrf));

    let mut note = json!({"csrf":csrf,"confirm":true,"bottle":bottle,"revision":"9007199254740993",
        "draft":draft_id,"date":"2024-02-29","rating":"0","nose":"<Private nose>\n",
        "tags":[" Smoke ","smoke"]});
    let body = note.to_string();
    server
        .request(POST, &server.origin(), MIME, &body, 401)
        .await;
    server.request(POST, &cookie, MIME, &body, 403).await;
    server.send(POST, &headers, &body, 415).await;
    server
        .request(POST, &headers, MIME, " ".repeat(400 * 1024 + 1), 413)
        .await;
    for (field, value, status) in [
        ("csrf", json!("wrong"), 403),
        ("confirm", json!(false), 422),
        ("revision", json!("9007199254740992"), 409),
        ("rating", json!(7.5), 400),
        ("date", json!("2023-02-29"), 422),
        ("extra", json!(true), 400),
        ("notes", json!("é".repeat(8193)), 422),
        ("tags", json!(vec!["tag"; 33]), 422),
    ] {
        let mut bad = note.clone();
        bad[field] = value;
        server
            .request(POST, &headers, MIME, bad.to_string(), status)
            .await;
    }
    for (key, status) in [("f", 409), ("a", 404)] {
        let mut bad = note.clone();
        bad["bottle"] = json!(key.repeat(32));
        bad["revision"] = json!("1");
        server
            .request(POST, &headers, MIME, bad.to_string(), status)
            .await;
    }
    let count = || sqlx::query_scalar::<_, i64>("SELECT count(*) FROM tasting").fetch_one(&pool);
    assert_eq!(count().await.unwrap(), 0);
    let saved = server.request(POST, &headers, MIME, &body, 303).await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    assert!(!saved.contains("Private nose"));
    server.request(POST, &headers, MIME, &body, 409).await;

    // A different draft on the same day, at the unchanged bottle revision.
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(!page.contains("Private nose"));
    let (_, rest) = page.split_once(r#"data-tasting="00000000000000000000000000000000" data-revision="9007199254740993" data-draft=""#).unwrap();
    let (new_id, _) = rest.split_once('"').unwrap();
    assert_ne!(new_id, draft_id);
    note["draft"] = json!(new_id);
    note["rating"] = Value::Null;
    let long = "\u{1}".repeat(16 * 1024);
    for field in ["nose", "palate", "finish", "notes"] {
        note[field] = json!(&long);
    }
    note["tags"] = json!(
        (0..32)
            .map(|i| format!("{}{:02}", "\u{1}".repeat(62), i))
            .collect::<Vec<_>>()
    );
    server
        .request(POST, &headers, MIME, note.to_string(), 303)
        .await;

    let rows: Vec<(String, String, Option<i64>, String)> = sqlx::query_as(
        "SELECT hex(bottle_id), date, rating, nose FROM tasting ORDER BY rating DESC",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            (
                bottle.clone(),
                "2024-02-29".into(),
                Some(0),
                "<Private nose>\n".into()
            ),
            (bottle, "2024-02-29".into(), None, long)
        ]
    );
    let tags: Vec<String> =
        sqlx::query_scalar("SELECT tag FROM tasting_tag WHERE hex(tasting_id) = upper(?)")
            .bind(draft_id)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(tags, ["smoke"]);
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tasting_tag")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(total, 33);
    pool.close().await;
}

#[tokio::test]
async fn wishlist_entry_saves_only_the_confirmed_draft_at_the_reviewed_release_revision() {
    legacy_ui!(wishlist_entry_saves_only_the_confirmed_draft_at_the_reviewed_release_revision);
    use caskhead::{
        application::wish,
        domain::{Price, ReleaseId, WishId, WishPriority, WishTarget},
    };
    use serde_json::{Value, json};

    const POST: &str = "POST /owner/wishlist";
    const MIME: &str = "application/json";
    const REVISION: &str = "9007199254740993";
    let server = Server::start().await;
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let empty = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&empty);
    let draft_id = |page: &str, release: &str, revision: Option<&str>| {
        let mut prefix = format!(r#"data-wish="{release}""#);
        if let Some(revision) = revision {
            prefix.push_str(&format!(r#" data-revision="{revision}""#));
        }
        prefix.push_str(" data-draft=\"");
        let (_, rest) = page.split_once(&prefix).unwrap();
        let (id, _) = rest.split_once('"').unwrap();
        assert_eq!(id.len(), 32);
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        assert_eq!(&id[12..13], "4");
        assert!(matches!(&id[16..17], "8" | "9" | "a" | "b"));
        id.to_owned()
    };
    assert!(empty.contains(r#"<script type="module" src="/owner/wish.js"></script>"#));
    assert!(empty.contains(r#"<template id="wish-editor">"#));
    assert!(empty.contains("<option>USD</option>") && !empty.contains("{currencies}"));
    assert_eq!(empty.matches("data-wish=").count(), 1);
    let named_id = draft_id(&empty, "", None);
    let script = server.send("GET /owner/wish.js", "", "", 200).await;
    assert!(script.contains("content-type: text/javascript") && !script.contains(csrf));
    server.send("GET /owner/wishlist", &cookie, "", 403).await;

    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,revision,archive_at) VALUES
         (zeroblob(16),'Sample active',9007199254740993,NULL),
         (x'ffffffffffffffffffffffffffffffff','Sample retired',1,CURRENT_TIMESTAMP);
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
         SELECT id,id,700,700,'sealed' FROM release;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let release = "0".repeat(32);
    let linked_id = draft_id(&page, &release, Some(REVISION));
    assert_ne!(named_id, linked_id);
    assert_ne!(draft_id(&page, "", None), linked_id);
    assert!(page.contains("Sample retired"));
    assert!(page.contains(r#"aria-labelledby="wish-0 release-0""#));
    assert_eq!(page.matches("data-wish=").count(), 2);

    let notes = "Private <wish>\n";
    let reference = "https://example.test/a";
    let named = json!({"csrf":csrf,"confirm":true,"draft":named_id,"name":"Sample wish",
        "priority":"high","notes":notes,"links":[reference,reference]});
    let mut linked = json!({"csrf":csrf,"confirm":true,"draft":linked_id,"release":release,
        "revision":REVISION,"priority":"normal","target_minor":"0","currency":"USD","links":[]});
    let body = named.to_string();
    server
        .request(POST, &server.origin(), MIME, &body, 401)
        .await;
    server.request(POST, &cookie, MIME, &body, 403).await;
    server.send(POST, &headers, &body, 415).await;
    server
        .request(POST, &headers, MIME, " ".repeat(320 * 1024 + 1), 413)
        .await;
    for (field, value, status) in [
        ("csrf", json!("wrong"), 403),
        ("confirm", json!(false), 422),
        ("release", json!(release), 422),
        ("target_minor", json!(0), 400),
        ("links", json!(["javascript:void(0)"]), 422),
    ] {
        let mut bad = named.clone();
        bad[field] = value;
        server
            .request(POST, &headers, MIME, bad.to_string(), status)
            .await;
    }
    for (target, revision, status) in [
        (release.clone(), "9007199254740992", 409),
        ("f".repeat(32), "1", 409),
        ("a".repeat(32), "1", 404),
    ] {
        let mut bad = linked.clone();
        bad["release"] = json!(target);
        bad["revision"] = json!(revision);
        server
            .request(POST, &headers, MIME, bad.to_string(), status)
            .await;
    }
    let count = || sqlx::query_scalar::<_, i64>("SELECT count(*) FROM wishlist").fetch_one(&pool);
    assert_eq!(count().await.unwrap(), 0);
    for body in [body, linked.to_string()] {
        let saved = server.request(POST, &headers, MIME, &body, 303).await;
        assert!(saved.contains("location: /owner/collection\r\n"));
        assert!(!saved.contains("Private <wish>") && !saved.contains(reference));
        server.request(POST, &headers, MIME, &body, 409).await;
    }
    // Replay with different data must not overwrite the confirmed wish.
    linked["target_minor"] = Value::Null;
    linked["currency"] = Value::Null;
    server
        .request(POST, &headers, MIME, linked.to_string(), 409)
        .await;

    let id = |hex: &str| WishId(u128::from_str_radix(hex, 16).unwrap().to_be_bytes());
    let named = wish(&pool, id(&named_id)).await.unwrap();
    assert_eq!(named.target, WishTarget::DraftName("Sample wish".into()));
    assert_eq!(named.priority, WishPriority::High);
    assert_eq!(named.target_price, None);
    assert_eq!(named.notes.as_deref(), Some(notes));
    assert_eq!(named.links, [reference, reference]);
    let linked = wish(&pool, id(&linked_id)).await.unwrap();
    assert_eq!(linked.target, WishTarget::Release(ReleaseId([0; 16])));
    assert_eq!(
        linked.target_price,
        Some(Price {
            minor: 0,
            currency: "USD".into()
        })
    );
    assert_eq!(count().await.unwrap(), 2);
    assert_eq!(entry_counts(&pool).await, (2, 2, 0));
    let release_revision: i64 =
        sqlx::query_scalar("SELECT revision FROM release WHERE id=zeroblob(16)")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(release_revision.to_string(), REVISION);
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(!page.contains("Sample wish") && !page.contains(reference));
}

#[tokio::test]
async fn tasting_history_is_private_bounded_and_scoped_to_the_selected_purchase() {
    legacy_ui!(tasting_history_is_private_bounded_and_scoped_to_the_selected_purchase);
    use caskhead::{
        application::add_tasting,
        domain::{BottleId, Rating, TastingDraft, TastingId},
    };
    use serde_json::{Value, json};

    const GET: &str = "GET /owner/tastings";
    const REVISION: &str = "9007199254740993";
    const NOTE: &str = "  <private> rye\n& tea  ";
    let server = Server::start().await;
    let cookie = server.login().await;
    let empty = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(!empty.contains("tasting-history"));
    let csrf = csrf_value(&empty);
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,revision,location) VALUES
         (zeroblob(16),zeroblob(16),700,500,'opened',9007199254740992,'Shelf A'),
         (x'ffffffffffffffffffffffffffffffff',zeroblob(16),700,700,'sealed',1,'Shelf B');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let first = BottleId([0; 16]);
    let other = BottleId([255; 16]);
    for n in 1..=12_u8 {
        let tasting = TastingDraft {
            date: if n == 1 { "2024-03-01" } else { "2024-02-29" }.into(),
            rating: (n == 1).then(|| Rating::from_tenths(0).unwrap()),
            nose: (n == 1).then(|| "Oak".into()),
            palate: (n == 1).then(|| "Pepper".into()),
            finish: (n == 1).then(|| "Dry".into()),
            notes: (n == 1).then(|| NOTE.into()),
            tags: if n == 1 { vec![" Rye ".into()] } else { vec![] },
        }
        .for_bottle(first)
        .unwrap();
        add_tasting(&pool, TastingId([n; 16]), tasting)
            .await
            .unwrap();
    }
    add_tasting(
        &pool,
        TastingId([42; 16]),
        TastingDraft {
            date: "2024-03-02".into(),
            notes: Some("Other purchase".into()),
            ..Default::default()
        }
        .for_bottle(other)
        .unwrap(),
    )
    .await
    .unwrap();
    sqlx::query("UPDATE bottle SET archive_at = CURRENT_TIMESTAMP, revision = revision + 1 WHERE id = zeroblob(16)")
        .execute(&pool)
        .await
        .unwrap();

    let filters = json!({"csrf":csrf,"search":"","kind":"","location":"","tag":"","status":"opened","sort":"name","archived":true});
    server
        .filters(
            &format!("{}{cookie}", server.origin()),
            &filters.to_string(),
            303,
        )
        .await;
    let html = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(html.contains("Archived · Opened") && !html.contains("Shelf B"));
    assert!(html.contains(r#"<script type="module" src="/owner/tasting-history.js"></script>"#));
    assert!(html.contains(r#"<template id="tasting-history">"#));
    assert!(html.contains(
        r#"aria-labelledby="tasting-history-0 release-0 volume-0 bottle-ref-0 location-0""#
    ));
    let bottle = "0".repeat(32);
    assert!(html.contains(&format!(
        r#"data-tasting-history="{bottle}" data-revision="{REVISION}""#
    )));
    assert!(!html.contains("&lt;private&gt;") && !html.contains("<private>"));
    let script = server
        .send("GET /owner/tasting-history.js", "", "", 200)
        .await;
    assert!(script.contains("text/javascript") && !script.contains(csrf));

    let bottle_header = |id: &str| format!("X-Caskhead-Bottle: {id}\r\n");
    let revision = |v: &str| format!("X-Caskhead-Revision: {v}\r\n");
    let before = |id: &str| format!("X-Caskhead-Before: {id}\r\n");
    let cursor = |n: u8| format!("{n:02x}").repeat(16);
    let target = bottle_header(&bottle);
    let selected = revision(REVISION);
    let csrf_header = format!("X-Caskhead-Csrf: {csrf}\r\n");
    let auth = format!("{cookie}{csrf_header}");
    let read = format!("{auth}{target}{selected}");
    for (headers, status) in [
        (format!("{csrf_header}{target}{selected}"), 401),
        (format!("{cookie}{target}{selected}"), 403),
        (format!("{read}{csrf_header}"), 403),
        (format!("{auth}{target}"), 400),
        (format!("{auth}{target}{}", revision("01")), 422),
        (
            format!("{auth}{target}{}", revision("9007199254740992")),
            409,
        ),
        (
            format!("{auth}{}{selected}", bottle_header(&cursor(7))),
            404,
        ),
        (format!("{read}{}", before("nope")), 422),
        (format!("{read}{0}{0}", before(&cursor(4))), 400),
        (format!("{read}{}", before(&cursor(42))), 404),
        (format!("{read}{}", before(&cursor(99))), 404),
    ] {
        let reply = server.send(GET, &headers, "", status).await;
        assert!(!reply.contains("<private>") && !reply.contains("Other purchase"));
    }
    server
        .send("GET /owner/tastings?before=1", &read, "", 400)
        .await;
    let reply = server.send(GET, &read, "", 200).await;
    let (headers, body) = reply.split_once("\r\n\r\n").unwrap();
    assert!(headers.contains("content-type: application/json"));
    assert!(!body.contains("Other purchase"));
    let first: Value = serde_json::from_str(body).unwrap();
    let notes = first["notes"].as_array().unwrap();
    assert_eq!(first["more"], true);
    let expected: Vec<_> = std::iter::once(1)
        .chain((4..=12).rev())
        .map(cursor)
        .collect();
    assert_eq!(
        notes
            .iter()
            .map(|note| note["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(
        notes[0],
        json!({"id":cursor(1),"date":"2024-03-01","rating":"0.0","nose":"Oak","palate":"Pepper","finish":"Dry","notes":NOTE,"tags":["rye"]})
    );
    assert_eq!(notes[1]["rating"], Value::Null);

    for (last, expected) in [(4, vec![cursor(3), cursor(2)]), (2, vec![])] {
        let older = format!("{read}{}", before(&cursor(last)));
        let reply = server.send(GET, &older, "", 200).await;
        let page: Value = serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(page["more"], false);
        let notes = page["notes"].as_array().unwrap();
        assert_eq!(
            notes
                .iter()
                .map(|note| note["id"].as_str().unwrap())
                .collect::<Vec<_>>(),
            expected
        );
    }
    pool.close().await;
}

#[tokio::test]
async fn tasting_history_rechecks_logout_after_database_wait() {
    logout_during_bottle_read("GET /owner/tastings", "X-Caskhead-Revision: 1\r\n").await;
}

#[tokio::test]
async fn wishlist_read_is_private_and_pages_wishes_with_current_state() {
    legacy_ui!(wishlist_read_is_private_and_pages_wishes_with_current_state);
    use caskhead::{
        application::add_wish,
        domain::{Price, ReleaseId, WishId, WishPriority, WishTarget, WishlistDraft},
    };
    use serde_json::{Value, json};

    const GET: &str = "GET /owner/wishlist";
    const NOTE: &str = "  <private> rye\n& tea  ";
    const REFERENCES: [&str; 3] = [
        "https://example.test/z",
        "https://example.test/a",
        "https://example.test/z",
    ];
    let server = Server::start().await;
    let cookie = server.login().await;
    let html = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(html.contains("No bottles"));
    assert!(
        html.contains(r#"<button type="button" id="show-wishlist" hidden>View wishlist</button>"#)
    );
    assert!(html.contains(r#"<template id="wishlist-view">"#));
    assert!(html.contains(r#"<script type="module" src="/owner/wishlist.js"></script>"#));
    let csrf = csrf_value(&html);
    let csrf_header = format!("X-Caskhead-Csrf: {csrf}\r\n");
    let auth = format!("{cookie}{csrf_header}");
    let script = server.send("GET /owner/wishlist.js", "", "", 200).await;
    assert!(script.contains("content-type: text/javascript") && !script.contains(csrf));
    let read = async |headers: &str| {
        let reply = server.send(GET, headers, "", 200).await;
        let (headers, body) = reply.split_once("\r\n\r\n").unwrap();
        assert!(headers.contains("content-type: application/json"));
        serde_json::from_str::<Value>(body).unwrap()
    };
    assert_eq!(read(&auth).await, json!({"wishes": [], "more": false}));

    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::query(
        "INSERT INTO release(id,name,revision) VALUES(zeroblob(16),'Original',9007199254740992)",
    )
    .execute(&pool)
    .await
    .unwrap();
    for n in 1..=12_u8 {
        let draft = WishlistDraft {
            target: if n == 1 {
                WishTarget::Release(ReleaseId([0; 16]))
            } else {
                WishTarget::DraftName("Draft rye".into())
            },
            priority: if n == 1 {
                WishPriority::High
            } else {
                WishPriority::Low
            },
            target_price: match n {
                1 => Some(Price {
                    minor: 0,
                    currency: "JPY".into(),
                }),
                12 => Some(Price {
                    minor: i64::MAX,
                    currency: "USD".into(),
                }),
                _ => None,
            },
            rarity: (n == 1).then(|| "Limited".into()),
            date: (n == 1).then(|| "2024-02-29".into()),
            notes: (n == 1).then(|| NOTE.into()),
            links: if n == 1 {
                REFERENCES.map(str::to_owned).into()
            } else {
                vec![]
            },
        };
        add_wish(&pool, WishId([n; 16]), draft).await.unwrap();
    }
    sqlx::raw_sql(
        "UPDATE wishlist SET created_at = CASE WHEN id = x'01010101010101010101010101010101'
             THEN '2025-05-03 00:00:00' ELSE '2025-05-02 00:00:00' END;
         UPDATE release SET name = 'Renamed', brand = 'Current brand',
             revision = revision + 1, archive_at = CURRENT_TIMESTAMP;
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,archive_at)
             VALUES(zeroblob(16),zeroblob(16),750,750,'sealed',CURRENT_TIMESTAMP);
         INSERT INTO wishlist_conversion(wish_id,bottle_id)
             VALUES(x'01010101010101010101010101010101',zeroblob(16));",
    )
    .execute(&pool)
    .await
    .unwrap();
    let html = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(
        !html.contains("Draft rye")
            && !html.contains("&lt;private&gt;")
            && !html.contains("<private>")
    );

    let id = |n: u8| format!("{n:02x}").repeat(16);
    let before = |n| format!("X-Caskhead-Before: {}\r\n", id(n));
    for (headers, status) in [
        (csrf_header.clone(), 401),
        (cookie.clone(), 403),
        (format!("{cookie}X-Caskhead-Csrf: invalid\r\n"), 403),
        (format!("{auth}{csrf_header}"), 403),
        (format!("{auth}X-Caskhead-Before: bad\r\n"), 422),
        (format!("{auth}{0}{0}", before(4)), 400),
        (format!("{auth}{}", before(99)), 404),
    ] {
        let denied = server.send(GET, &headers, "", status).await;
        assert!(!denied.contains("<private>") && !denied.contains("\"wishes\""));
    }
    server
        .send("GET /owner/wishlist?before=4", &auth, "", 400)
        .await;

    let first = read(&auth).await;
    let ids = |page: &Value| {
        page["wishes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|wish| wish["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(first["more"], true);
    assert_eq!(
        ids(&first),
        std::iter::once(1)
            .chain((4..=12).rev())
            .map(id)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        first["wishes"][0],
        json!({
            "id": id(1), "name": "Renamed", "release": id(0), "brand": "Current brand",
            "revision": "9007199254740993", "retired": true, "bottle": id(0), "priority": "high",
            "target_minor": "0", "currency": "JPY", "rarity": "Limited", "date": "2024-02-29",
            "notes": NOTE, "links": REFERENCES,
        })
    );
    assert_eq!(first["wishes"][1]["target_minor"], "9223372036854775807");
    assert_eq!(
        first["wishes"][2],
        json!({
            "id": id(11), "name": "Draft rye", "release": null, "brand": null, "revision": null,
            "retired": false, "bottle": null, "priority": "low", "target_minor": null,
            "currency": null, "rarity": null, "date": null, "notes": null, "links": [],
        })
    );
    // Newer saves between requests must not shift the page boundary.
    sqlx::query("INSERT INTO wishlist(id,draft_name,priority,created_at) VALUES(?, 'New', 'normal', '2025-05-04 00:00:00')")
        .bind([13_u8; 16])
        .execute(&pool)
        .await
        .unwrap();
    let second = read(&format!("{auth}{}", before(4))).await;
    assert_eq!(ids(&second), [id(3), id(2)]);
    assert_eq!(second["more"], false);
    assert_eq!(
        read(&format!("{auth}{}", before(2))).await,
        json!({"wishes": [], "more": false})
    );
}

#[tokio::test]
async fn wishlist_read_rechecks_logout_after_database_wait() {
    let reply = logout_during_owner_read("GET /owner/wishlist", "").await;
    assert!(!reply.contains("\"wishes\""));
}

#[tokio::test]
async fn metadata_controls_only_target_active_bottles() {
    legacy_ui!(metadata_controls_only_target_active_bottles);
    let server = Server::start().await;
    let cookie = server.login().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,revision,archive_at) VALUES
         (zeroblob(16),zeroblob(16),700,500,'opened',9007199254740993,NULL),
         (x'ffffffffffffffffffffffffffffffff',zeroblob(16),600,600,'sealed',1,CURRENT_TIMESTAMP);",
    ).execute(&pool).await.unwrap();
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(page.contains("Edit tags and fields</button>"));
    assert!(
        page.contains(r#"aria-labelledby="metadata-0 release-0 volume-0 bottle-ref-0 location-0""#)
    );
    assert!(page.contains(
        r#"data-metadata="00000000000000000000000000000000" data-revision="9007199254740993""#
    ));
    assert!(page.contains("/owner/metadata.js") && page.contains("Review changes"));
    let script = server.send("GET /owner/metadata.js", "", "", 200).await;
    assert!(script.contains("text/javascript") && !script.contains(csrf_value(&page)));
    let filters = serde_json::json!({"csrf":csrf_value(&page),"search":"","kind":"","location":"","tag":"","status":"sealed","sort":"name","archived":true});
    server
        .filters(
            &format!("{}{cookie}", server.origin()),
            &filters.to_string(),
            303,
        )
        .await;
    let archived = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(archived.contains("Restore bottle"));
    assert!(!archived.contains("/owner/metadata.js") && !archived.contains("data-metadata="));
    assert!(!archived.contains("/owner/tasting.js") && !archived.contains("data-tasting="));
    pool.close().await;
}

#[tokio::test]
async fn metadata_allows_a_full_set_even_with_json_escaping() {
    use serde_json::json;
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,revision) VALUES
         (zeroblob(16),zeroblob(16),700,500,'opened',1);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let id = "0".repeat(32);
    // Each control character takes six bytes on the wire, one in the domain.
    let tags: Vec<_> = (0..32)
        .map(|i| format!("{i:02}{}", "\x01".repeat(62)))
        .collect();
    let fields: Vec<_> = tags
        .iter()
        .map(|name| (name, "text", "\x01".repeat(1024)))
        .collect();
    let body =
        json!({"csrf":csrf,"confirm":true,"bottle":id,"revision":"1","tags":tags,"fields":fields})
            .to_string();
    assert!(body.len() > 214 * 1024);
    server
        .request(
            "POST /owner/metadata",
            &format!("{}{cookie}", server.origin()),
            "application/json",
            body,
            303,
        )
        .await;
    let read = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {id}\r\nX-Caskhead-Revision: 2\r\n"
    );
    let reply = server.send("GET /owner/metadata", &read, "", 200).await;
    let data: serde_json::Value =
        serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(data, json!({"tags":tags,"fields":fields}));
    pool.close().await;
}

#[tokio::test]
async fn metadata_rechecks_logout_after_database_wait() {
    logout_during_bottle_read("GET /owner/metadata", "X-Caskhead-Revision: 1\r\n").await;
}

#[tokio::test]
async fn metadata_round_trips_one_active_purchase_without_type_coercion() {
    legacy_ui!(metadata_round_trips_one_active_purchase_without_type_coercion);
    use serde_json::json;
    const GET: &str = "GET /owner/metadata";
    const POST: &str = "POST /owner/metadata";
    const JSON: &str = "application/json";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,revision,archive_at) VALUES
         (zeroblob(16),zeroblob(16),700,500,'opened',9007199254740993,NULL),
         (x'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',zeroblob(16),700,700,'sealed',1,NULL),
         (x'ffffffffffffffffffffffffffffffff',zeroblob(16),600,600,'sealed',1,CURRENT_TIMESTAMP);",
    ).execute(&pool).await.unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let id = "0".repeat(32);
    let rev = "9007199254740993";
    let read = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {id}\r\nX-Caskhead-Revision: {rev}\r\n"
    );
    for (headers, code) in [
        (read.replace(&cookie, ""), 401),
        (read.replace(csrf, "wrong"), 403),
        (format!("{read}X-Caskhead-Revision: 1\r\n"), 400),
        (read.replace(rev, "1"), 409),
        (read.replace(&id, &"b".repeat(32)), 404),
        (read.replace(&id, &"f".repeat(32)).replace(rev, "1"), 409),
    ] {
        server.send(GET, &headers, "", code).await;
    }
    let details = |reply: String| {
        assert!(reply.contains("content-type: application/json\r\n"));
        serde_json::from_str::<serde_json::Value>(reply.split_once("\r\n\r\n").unwrap().1).unwrap()
    };
    let empty = json!({"tags":[],"fields":[]});
    assert_eq!(details(server.send(GET, &read, "", 200).await), empty);
    let headers = format!("{}{cookie}", server.origin());
    let fields = json!([
        ["Batch", "text", "001"],
        ["Note", "text", "<Private>\r\n&"],
        ["Offset", "integer", "-9223372036854775808"],
        ["Signed", "flag", "false"]
    ]);
    let mut edit = json!({"csrf":csrf,"confirm":true,"bottle":id,"revision":rev,
        "tags":[" Gift ","GIFT","Oak"],"fields":fields});
    let body = edit.to_string();
    server
        .request(POST, &server.origin(), JSON, &body, 401)
        .await;
    server.request(POST, &cookie, JSON, &body, 403).await;
    server.send(POST, &headers, &body, 415).await;
    server
        .request(POST, &headers, JSON, " ".repeat(224 * 1024 + 1), 413)
        .await;
    for (field, value, status) in [
        ("csrf", json!("incorrect"), 403),
        ("confirm", json!(false), 422),
        ("revision", json!("1"), 409),
        ("extra", json!(true), 400),
        ("tags", json!([" "]), 422),
        ("tags", json!(vec!["tag"; 33]), 422),
        ("fields", json!([["n", "integer", 1]]), 400),
        ("fields", json!([["n", "integer", "001"]]), 422),
        (
            "fields",
            json!([["n", "integer", "9223372036854775808"]]),
            422,
        ),
        ("fields", json!([["n", "flag", "0"]]), 422),
        ("fields", json!([["n", "other", "1"]]), 422),
        (
            "fields",
            json!([["n", "text", "x"], [" n ", "flag", "true"]]),
            422,
        ),
        ("fields", json!([["n", "text", "é".repeat(513)]]), 422),
    ] {
        let mut bad = edit.clone();
        bad[field] = value;
        server
            .request(POST, &headers, JSON, bad.to_string(), status)
            .await;
    }
    for key in ["tags", "fields"] {
        let mut bad = edit.clone();
        bad.as_object_mut().unwrap().remove(key);
        server
            .request(POST, &headers, JSON, bad.to_string(), 400)
            .await;
    }
    let mut archived = edit.clone();
    archived["bottle"] = "f".repeat(32).into();
    archived["revision"] = "1".into();
    server
        .request(POST, &headers, JSON, archived.to_string(), 409)
        .await;
    server.request(POST, &headers, JSON, &body, 303).await;
    server.request(POST, &headers, JSON, &body, 409).await;
    assert!(!server.send(GET, &read, "", 409).await.contains("Private"));
    let next = "9007199254740994";
    assert_eq!(
        details(server.send(GET, &read.replace(rev, next), "", 200).await),
        json!({"tags":["gift","oak"],"fields":fields})
    );
    let other = read.replace(&id, &"a".repeat(32)).replace(rev, "1");
    assert_eq!(details(server.send(GET, &other, "", 200).await), empty);
    assert!(
        !server
            .send("GET /owner/collection", &cookie, "", 200)
            .await
            .contains("Private")
    );
    edit["revision"] = next.into();
    let saved = json!({"tags":["gift","oak"],"fields":fields});
    for target in ["tag", "name", "value"] {
        for escape in [r"\ud800", r"\udc00"] {
            let mut draft = edit.clone();
            match target {
                "tag" => draft["tags"] = json!(["WIRE_UNICODE"]),
                "name" => draft["fields"] = json!([["WIRE_UNICODE", "text", "value"]]),
                _ => draft["fields"] = json!([["name", "text", "WIRE_UNICODE"]]),
            }
            let wire = draft.to_string().replace("WIRE_UNICODE", escape);
            server.request(POST, &headers, JSON, wire, 400).await;
            assert_eq!(
                details(server.send(GET, &read.replace(rev, next), "", 200).await),
                saved
            );
        }
    }
    // A well-formed surrogate pair on the wire is accepted and stored as a
    // supplementary Unicode scalar in each metadata text position.
    edit["tags"] = json!(["WIRE_UNICODE"]);
    edit["fields"] = json!([["WIRE_UNICODE", "text", "WIRE_UNICODE"]]);
    let corrected = edit.to_string().replace("WIRE_UNICODE", r"\ud83d\ude00");
    server.request(POST, &headers, JSON, corrected, 303).await;
    let corrected_revision = "9007199254740995";
    assert_eq!(
        details(
            server
                .send(GET, &read.replace(rev, corrected_revision), "", 200)
                .await
        ),
        json!({"tags":["😀"],"fields":[["😀", "text", "😀"]]})
    );
    edit["revision"] = corrected_revision.into();
    edit["tags"] = json!([]);
    edit["fields"] = json!([]);
    server
        .request(POST, &headers, JSON, edit.to_string(), 303)
        .await;
    assert_eq!(
        details(
            server
                .send(GET, &read.replace(rev, "9007199254740996"), "", 200)
                .await
        ),
        empty
    );
    pool.close().await;
}

#[tokio::test]
async fn retirement_rechecks_logout_after_database_wait() {
    logout_during_bottle_read(
        "GET /owner/retirement",
        "X-Caskhead-Release: 00000000000000000000000000000000\r\nX-Caskhead-Revision: 1\r\n",
    )
    .await;
}

#[tokio::test]
async fn retirement_needs_current_impact_and_never_archives_bottles() {
    legacy_ui!(retirement_needs_current_impact_and_never_archives_bottles);
    use serde_json::json;
    const GET: &str = "GET /owner/retirement";
    const POST: &str = "POST /owner/retirement";
    const JSON: &str = "application/json";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,notes,revision) VALUES(zeroblob(16),'Shared','Private',9007199254740993);
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,archive_at) VALUES
         (zeroblob(16),zeroblob(16),700,500,'opened',NULL),
         (x'ffffffffffffffffffffffffffffffff',zeroblob(16),600,600,'sealed',CURRENT_TIMESTAMP);"
    ).execute(&pool).await.unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let id = "0".repeat(32);
    let rev = "9007199254740993";
    let read = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Release: {id}\r\nX-Caskhead-Revision: {rev}\r\n"
    );
    for (headers, code) in [
        (read.replace(&cookie, ""), 401),
        (read.replace(csrf, "bad"), 403),
        (format!("{read}X-Caskhead-Revision: 1\r\n"), 400),
        (read.replace(rev, "1"), 409),
        (read.replace(&id, &"a".repeat(32)), 404),
    ] {
        assert!(
            !server
                .send(GET, &headers, "", code)
                .await
                .contains("purchases")
        );
    }
    let impact = |reply: &str| {
        assert!(reply.contains("content-type: application/json\r\n"));
        serde_json::from_str::<serde_json::Value>(reply.split_once("\r\n\r\n").unwrap().1).unwrap()
    };
    assert_eq!(
        impact(&server.send(GET, &read, "", 200).await),
        json!({"purchases":"2","retired":false})
    );
    let headers = format!("{}{cookie}", server.origin());
    let mut change = json!({"csrf":csrf,"confirm":true,"release":id,"revision":rev,"purchases":"2","action":"retire"});
    let body = change.to_string();
    server
        .request(POST, &server.origin(), JSON, &body, 401)
        .await;
    server.request(POST, &cookie, JSON, &body, 403).await;
    server.send(POST, &headers, &body, 415).await;
    server
        .request(POST, &headers, JSON, " ".repeat(1025), 413)
        .await;
    for (field, value, code) in [
        ("csrf", "wrong".into(), 403),
        ("confirm", false.into(), 422),
        ("revision", "1".into(), 409),
        ("action", "restore".into(), 422),
        ("action", "delete".into(), 422),
        ("action", json!({"retire":null}), 400),
        ("purchases", "1".into(), 409),
        ("purchases", "02".into(), 422),
        ("notes", "ignored".into(), 400),
    ] {
        let mut bad = change.clone();
        bad[field] = value;
        server
            .request(POST, &headers, JSON, bad.to_string(), code)
            .await;
    }
    sqlx::query("INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status) VALUES(x'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',zeroblob(16),500,500,'sealed')").execute(&pool).await.unwrap();
    server.request(POST, &headers, JSON, &body, 409).await;
    change["purchases"] = "3".into();
    server
        .request(POST, &headers, JSON, change.to_string(), 303)
        .await;
    server
        .request(POST, &headers, JSON, change.to_string(), 409)
        .await;
    server.send(GET, &read, "", 409).await;
    let next = "9007199254740994";
    let retired_read = read.replace(rev, next);
    assert_eq!(
        impact(&server.send(GET, &retired_read, "", 200).await),
        json!({"purchases":"3","retired":true})
    );
    let retired = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(retired.matches("<h2>Shared</h2>").count(), 2);
    assert!(
        page.contains(
            r#"aria-labelledby="retirement-0 release-0 volume-0 bottle-ref-0 location-0""#
        )
    );
    assert!(page.contains(&format!(r#"data-retirement="{id}" data-revision="{rev}" data-action="retire">Retire shared release</button>"#)));
    assert_eq!(
        retired.matches("Restore shared release</button>").count(),
        2
    );
    assert!(retired.contains(&format!(
        r#"data-retirement="{id}" data-revision="{next}" data-action="restore""#
    )));
    for view in [&page, &retired] {
        assert!(view.contains("/owner/retirement.js"));
        assert!(
            view.contains(r#"id="confirm-retirement" aria-describedby="effect impact" disabled"#)
        );
    }
    let script = server.send("GET /owner/retirement.js", "", "", 200).await;
    assert!(script.contains("text/javascript") && !script.contains(csrf));
    assert!(!retired.contains("data-release=") && !retired.contains("data-shared="));
    change["revision"] = next.into();
    server
        .request(POST, &headers, JSON, change.to_string(), 409)
        .await;
    change["action"] = "restore".into();
    server
        .request(POST, &headers, JSON, change.to_string(), 303)
        .await;
    server
        .request(POST, &headers, JSON, change.to_string(), 409)
        .await;
    // Compare on one SQLite connection to detect commits by the HTTP server.
    let mut observer = pool.acquire().await.unwrap();
    let version_before: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    let stale = server.send(GET, &retired_read, "", 409).await;
    assert!(!stale.contains(r#""purchases""#) && !stale.contains(r#""retired""#));

    let restored = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(restored.matches("data-release=").count(), 2);
    let restored_revision = "9007199254740995";
    assert_eq!(
        restored
            .matches(&format!(
                r#"data-retirement="{id}" data-revision="{restored_revision}" data-action="retire""#
            ))
            .count(),
        2
    );
    let restored_read = read.replace(rev, restored_revision);
    assert_eq!(
        impact(&server.send(GET, &restored_read, "", 200).await),
        json!({"purchases":"3","retired":false})
    );
    let version_after: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    assert_eq!(
        version_after, version_before,
        "retirement rereads wrote to the store"
    );
    drop(observer);
    let state:(i64,i64,i64)=sqlx::query_as("SELECT revision,(SELECT count(*) FROM bottle WHERE revision=1),(SELECT count(*) FROM bottle_history) FROM release WHERE archive_at IS NULL AND notes='Private'").fetch_one(&pool).await.unwrap();
    assert_eq!(state, (9007199254740995, 3, 0));
    pool.close().await;
}

#[tokio::test]
async fn owner_barcode_save_is_confirmed_revision_checked_and_persistent() {
    legacy_ui!(owner_barcode_save_is_confirmed_revision_checked_and_persistent);
    use serde_json::json;
    const POST: &str = "POST /owner/barcode";
    const JSON: &str = "application/json";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,revision,archive_at) VALUES
         (zeroblob(16),'Active shared',9007199254740993,NULL),
         (x'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa','Retired',7,CURRENT_TIMESTAMP);
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location) VALUES
         (zeroblob(16),zeroblob(16),700,500,'opened','Shelf one'),
         (x'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',zeroblob(16),750,750,'sealed','Shelf two'),
         (x'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',x'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',500,500,'sealed','Retired shelf');",
    ).execute(&pool).await.unwrap();
    type Purchase = (Vec<u8>, Vec<u8>, i64, i64, String, String, i64);
    const PURCHASES: &str = "SELECT id,release_id,capacity_ml,remaining_ml,status,location,revision FROM bottle ORDER BY id";
    let before: Vec<Purchase> = sqlx::query_as(PURCHASES).fetch_all(&pool).await.unwrap();
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let id = "0".repeat(32);
    let revision = "9007199254740993";
    let module = r#"<script type="module" src="/owner/barcode.js"></script>"#;
    let template = r#"<template id="barcode-form">"#;
    assert_eq!(page.matches(module).count(), 1);
    assert_eq!(page.matches(template).count(), 1);
    assert_eq!(
        page.matches(&format!(
            r#"data-barcode="{id}" data-revision="{revision}""#
        ))
        .count(),
        2
    );
    assert!(!page.contains(r#"data-barcode="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa""#));
    let valid = json!({"csrf":csrf,"confirm":true,"release":id,"revision":revision,
        "format":"UPC_A","digits":"012000003455","package_ml":700});
    let body = valid.to_string();
    server
        .request(POST, &server.origin(), JSON, &body, 401)
        .await;
    server.request(POST, &cookie, JSON, &body, 403).await;
    server
        .request(
            POST,
            &format!("{cookie}Origin: http://untrusted.invalid\r\n"),
            JSON,
            &body,
            403,
        )
        .await;
    server.send(POST, &headers, &body, 415).await;
    server
        .request(POST, &headers, JSON, " ".repeat(1025), 413)
        .await;
    for malformed in [
        "[]".to_owned(),
        body.replacen('{', r#"{"confirm":true,"#, 1),
        body.replace(r#""confirm":true,"#, ""),
        body.replace(r#""package_ml":700"#, r#""package_ml":"700""#),
    ] {
        server.request(POST, &headers, JSON, malformed, 400).await;
    }
    for (field, value, status) in [
        ("csrf", "wrong".into(), 403),
        ("confirm", false.into(), 422),
        ("release", "not-a-release".into(), 422),
        ("revision", "01".into(), 422),
        ("revision", "9007199254740992".into(), 409),
        ("release", "f".repeat(32).into(), 409),
        ("format", "UNKNOWN".into(), 422),
        ("digits", "012000003456".into(), 422),
        ("digits", "123".into(), 422),
        ("package_ml", 0.into(), 422),
        ("package_ml", (-1).into(), 422),
        ("package_ml", 750.5.into(), 422),
        ("package_ml", 4_294_967_296u64.into(), 422),
        ("extra", true.into(), 400),
    ] {
        let mut bad = valid.clone();
        bad[field] = value;
        server
            .request(POST, &headers, JSON, bad.to_string(), status)
            .await;
    }
    let mut retired = valid.clone();
    retired["release"] = "a".repeat(32).into();
    retired["revision"] = "7".into();
    server
        .request(POST, &headers, JSON, retired.to_string(), 409)
        .await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM barcode")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    let reply = server.request(POST, &headers, JSON, &body, 303).await;
    assert!(reply.contains("location: /owner/collection\r\n"));
    server.request(POST, &headers, JSON, &body, 303).await;
    let mut equivalent = valid.clone();
    equivalent["format"] = "EAN_13".into();
    equivalent["digits"] = "0012000003455".into();
    server
        .request(POST, &headers, JSON, equivalent.to_string(), 303)
        .await;
    equivalent["format"] = "UPC_E".into();
    equivalent["digits"] = "01234505".into();
    server
        .request(POST, &headers, JSON, equivalent.to_string(), 303)
        .await;
    equivalent["package_ml"] = 750.into();
    server
        .request(POST, &headers, JSON, equivalent.to_string(), 303)
        .await;
    let mut ean8 = valid.clone();
    ean8["format"] = "EAN_8".into();
    ean8["digits"] = "00000116".into();
    server
        .request(POST, &headers, JSON, ean8.to_string(), 303)
        .await;
    // A once-valid request must not succeed after retirement, even on replay.
    sqlx::query("UPDATE release SET archive_at=CURRENT_TIMESTAMP, revision=revision+1 WHERE id=zeroblob(16)")
        .execute(&pool).await.unwrap();
    server.request(POST, &headers, JSON, &body, 409).await;
    let mut current_retired = valid.clone();
    current_retired["revision"] = "9007199254740994".into();
    server
        .request(POST, &headers, JSON, current_retired.to_string(), 409)
        .await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(!page.contains("data-barcode="));
    assert!(!page.contains(module));
    assert!(!page.contains(template));
    pool.close().await;
    let reopened = caskhead::storage::open(server.dir.path()).await.unwrap();
    let choices: Vec<(String, Vec<u8>, i64)> = sqlx::query_as(
        "SELECT gtin14,release_id,package_ml FROM barcode ORDER BY gtin14,release_id,package_ml",
    )
    .fetch_all(&reopened)
    .await
    .unwrap();
    assert_eq!(
        choices,
        vec![
            ("00000000000116".to_owned(), vec![0; 16], 700),
            ("00012000003455".to_owned(), vec![0; 16], 700),
            ("00012000003455".to_owned(), vec![0; 16], 750),
        ]
    );
    let after: Vec<Purchase> = sqlx::query_as(PURCHASES)
        .fetch_all(&reopened)
        .await
        .unwrap();
    assert_eq!(before, after);
    let history: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle_history")
        .fetch_one(&reopened)
        .await
        .unwrap();
    assert_eq!(history, 0);
    reopened.close().await;
}

#[tokio::test]
async fn shared_release_requires_reviewed_revision_and_purchase_count() {
    legacy_ui!(shared_release_requires_reviewed_revision_and_purchase_count);
    use serde_json::json;
    const GET: &str = "GET /owner/release";
    const POST: &str = "POST /owner/release";
    const JSON: &str = "application/json";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO distillery(id,name) VALUES(zeroblob(16),'Sample');
         INSERT INTO release(id,name,distillery_id,brand,type,age_years,abv_bp,batch,release_year,mash_bill,cask,notes,revision)
         VALUES(zeroblob(16),'Shared',zeroblob(16),'Brand','Rye',0,4567,'001',2001,'Grain','Oak','Private',9007199254740993);
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,archive_at) VALUES
         (zeroblob(16),zeroblob(16),700,500,'opened',NULL),
         (x'ffffffffffffffffffffffffffffffff',zeroblob(16),600,600,'sealed',CURRENT_TIMESTAMP);",
    ).execute(&pool).await.unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(!page.contains("Private") && !page.contains("Grain"));
    assert!(page.contains("Edit shared release</button>"));
    assert!(
        page.contains(r#"aria-labelledby="shared-0 release-0 volume-0 bottle-ref-0 location-0""#)
    );
    assert!(page.contains(
        r#"data-shared="00000000000000000000000000000000" data-revision="9007199254740993""#
    ));
    assert!(page.contains("/owner/release.js") && page.contains("Save shared changes"));
    // The impact warning must remain visible at confirmation after long notes.
    assert!(page.contains(r#"id="save" aria-describedby="confirm-impact""#));
    let script = server.send("GET /owner/release.js", "", "", 200).await;
    assert!(script.contains("text/javascript") && !script.contains(csrf_value(&page)));
    let csrf = csrf_value(&page);
    let id = "0".repeat(32);
    let rev = "9007199254740993";
    let read = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Release: {id}\r\nX-Caskhead-Revision: {rev}\r\n"
    );
    for (headers, code) in [
        (read.replace(&cookie, ""), 401),
        (read.replace(csrf, "bad"), 403),
        (format!("{read}X-Caskhead-Release: {id}\r\n"), 400),
        (read.replace(rev, "1"), 409),
        (read.replace(&id, &"a".repeat(32)), 404),
    ] {
        assert!(
            !server
                .send(GET, &headers, "", code)
                .await
                .contains("Private")
        );
    }
    let details = |reply: &str| {
        assert!(reply.contains("content-type: application/json\r\n"));
        serde_json::from_str::<serde_json::Value>(reply.split_once("\r\n\r\n").unwrap().1).unwrap()
    };
    let mut draft = details(&server.send(GET, &read, "", 200).await);
    assert_eq!(
        draft,
        json!({"purchases":"2","name":"Shared","brand":"Brand","kind":"Rye","age_years":"0","abv_bp":"4567","batch":"001","release_year":"2001","mash_bill":"Grain","cask":"Oak","notes":"Private"})
    );
    let original = draft.clone();
    draft["name"] = "New <Rye>\u{feff}\u{85} end".into();
    draft["brand"] = "".into();
    draft["notes"] = "One\r\nTwo\u{feff}\u{85} end".into();
    let mut edit = draft.clone();
    edit["csrf"] = csrf.into();
    edit["release"] = id.into();
    edit["revision"] = rev.into();
    edit["confirm"] = true.into();
    let headers = format!("{}{cookie}", server.origin());
    let body = edit.to_string();
    server
        .request(POST, &server.origin(), JSON, &body, 401)
        .await;
    server.request(POST, &cookie, JSON, &body, 403).await;
    server.send(POST, &headers, &body, 415).await;
    server
        .request(POST, &headers, JSON, " ".repeat(120 * 1024 + 1), 413)
        .await;
    for (field, value, code) in [
        ("csrf", "wrong".into(), 403),
        ("confirm", false.into(), 422),
        ("revision", "1".into(), 409),
        ("purchases", "1".into(), 409),
        ("name", " ".into(), 422),
        ("name", " \u{85}\t".into(), 422),
        ("notes", " \u{85}\t".into(), 422),
        ("brand", "é".repeat(257).into(), 422),
        ("age_years", "65536".into(), 422),
        ("abv_bp", "10001".into(), 422),
        ("release_year", "0".into(), 422),
        ("release_year", "0001".into(), 422),
        ("notes", "x".repeat(16385).into(), 422),
        ("distillery_id", serde_json::Value::Null, 400),
    ] {
        let mut bad = edit.clone();
        bad[field] = value;
        server
            .request(POST, &headers, JSON, bad.to_string(), code)
            .await;
    }
    assert_eq!(details(&server.send(GET, &read, "", 200).await), original);
    let mut incomplete = edit.clone();
    incomplete.as_object_mut().unwrap().remove("notes");
    server
        .request(POST, &headers, JSON, incomplete.to_string(), 400)
        .await;
    // Adding a purchase changes the impact without incrementing the release revision.
    sqlx::query("INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status) VALUES(x'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',zeroblob(16),500,500,'sealed')").execute(&pool).await.unwrap();
    server.request(POST, &headers, JSON, &body, 409).await;
    edit["purchases"] = "3".into();
    draft["purchases"] = "3".into();
    server
        .request(POST, &headers, JSON, edit.to_string(), 303)
        .await;
    server
        .request(POST, &headers, JSON, edit.to_string(), 409)
        .await;
    server.send(GET, &read, "", 409).await;
    assert_eq!(
        details(
            &server
                .send(GET, &read.replace(rev, "9007199254740994"), "", 200)
                .await
        ),
        draft
    );
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(page.matches("New &lt;Rye&gt;").count(), 2);
    let state:(i64,i64,i64) = sqlx::query_as("SELECT distillery_id=zeroblob(16),(SELECT count(*) FROM bottle WHERE revision=1),(SELECT count(*) FROM bottle_history) FROM release").fetch_one(&pool).await.unwrap();
    assert_eq!(state, (1, 3, 0));

    // Valid text can expand sixfold in a JSON request or response.
    edit["revision"] = "9007199254740994".into();
    for field in [
        "name",
        "brand",
        "kind",
        "batch",
        "mash_bill",
        "cask",
        "notes",
    ] {
        let limit = if field == "notes" { 16384 } else { 512 };
        draft[field] = "\u{1}".repeat(limit).into();
        edit[field] = draft[field].clone();
    }
    server
        .request(POST, &headers, JSON, edit.to_string(), 303)
        .await;
    let reply = server
        .send(GET, &read.replace(rev, "9007199254740995"), "", 200)
        .await;
    assert_eq!(details(&reply), draft);
    sqlx::query("UPDATE release SET archive_at=CURRENT_TIMESTAMP, revision=revision+1")
        .execute(&pool)
        .await
        .unwrap();
    edit["revision"] = "9007199254740996".into();
    server
        .send(GET, &read.replace(rev, "9007199254740996"), "", 409)
        .await;
    server
        .request(POST, &headers, JSON, edit.to_string(), 409)
        .await;
    pool.close().await;
}

#[tokio::test]
async fn acquisition_is_private_lossless_and_revision_checked() {
    legacy_ui!(acquisition_is_private_lossless_and_revision_checked);
    use serde_json::json;
    const GET: &str = "GET /owner/acquisition";
    const POST: &str = "POST /owner/acquisition";
    const JSON: &str = "application/json";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location,revision,purchase_date,cost_minor,currency,archive_at) VALUES
         (zeroblob(16),zeroblob(16),700,500,'opened','First',9007199254740993,'2024-02-29',9223372036854775807,'USD',NULL),
         (x'ffffffffffffffffffffffffffffffff',zeroblob(16),600,600,'sealed','Other',1,NULL,NULL,NULL,CURRENT_TIMESTAMP);",
    ).execute(&pool).await.unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(!page.contains("9223372036854775807") && !page.contains("2024-02-29"));
    assert!(page.contains("Edit purchase</button>"));
    assert!(
        page.contains(r#"aria-labelledby="purchase-0 release-0 volume-0 bottle-ref-0 location-0""#)
    );
    assert!(page.contains(
        r#"data-purchase="00000000000000000000000000000000" data-revision="9007199254740993""#
    ));
    assert!(page.contains("/owner/acquisition.js") && page.contains("<option>JPY</option>"));
    let script = server.send("GET /owner/acquisition.js", "", "", 200).await;
    assert!(script.contains("text/javascript") && !script.contains(csrf_value(&page)));
    let csrf = csrf_value(&page);
    let id = "0".repeat(32);
    let rev = "9007199254740993";
    let read = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {id}\r\nX-Caskhead-Revision: {rev}\r\n"
    );
    for (headers, code) in [
        (read.replace(&cookie, ""), 401),
        (read.replace(csrf, "wrong"), 403),
        (format!("{read}X-Caskhead-Revision: 1\r\n"), 400),
        (read.replace(rev, "1"), 409),
        (read.replace(&id, &"a".repeat(32)), 404),
        (read.replace(&id, &"f".repeat(32)).replace(rev, "1"), 409),
    ] {
        let reply = server.send(GET, &headers, "", code).await;
        assert!(!reply.contains("2024-02-29"));
    }
    let details = |reply: &str| {
        assert!(reply.contains("content-type: application/json\r\n"));
        serde_json::from_str::<serde_json::Value>(reply.split_once("\r\n\r\n").unwrap().1).unwrap()
    };
    let loaded = server.send(GET, &read, "", 200).await;
    assert_eq!(
        details(&loaded),
        json!({"purchase_date":"2024-02-29","cost_minor":"9223372036854775807","currency":"USD","location":"First"})
    );
    let headers = format!("{}{cookie}", server.origin());
    let edit = json!({"csrf":csrf,"confirm":true,"bottle":id,"revision":rev,
        "purchase_date":"2020-02-29","cost_minor":"0","currency":"JPY","location":"A <B> & C\r\nShelf\u{feff}\u{85} end"});
    let body = edit.to_string();
    server
        .request(POST, &server.origin(), JSON, &body, 401)
        .await;
    server.request(POST, &cookie, JSON, &body, 403).await;
    server.send(POST, &headers, &body, 415).await;
    server
        .request(POST, &headers, JSON, " ".repeat(4097), 413)
        .await;
    for (field, value, status) in [
        ("csrf", "incorrect".into(), 403),
        ("confirm", false.into(), 422),
        ("revision", "1".into(), 409),
        ("purchase_date", "2023-02-29".into(), 422),
        ("cost_minor", 0.into(), 400),
        ("cost_minor", "".into(), 422),
        ("cost_minor", "-1".into(), 422),
        ("cost_minor", "01".into(), 422),
        ("cost_minor", "9223372036854775808".into(), 422),
        ("currency", "".into(), 422),
        ("currency", "ZZZ".into(), 422),
        ("location", "é".repeat(257).into(), 422),
        ("location", " \u{85}\t".into(), 422),
        ("notes", "bad".into(), 400),
    ] {
        let mut bad = edit.clone();
        bad[field] = value;
        server
            .request(POST, &headers, JSON, bad.to_string(), status)
            .await;
    }
    assert_eq!(
        details(&server.send(GET, &read, "", 200).await),
        details(&loaded)
    );
    let mut incomplete = edit.clone();
    incomplete.as_object_mut().unwrap().remove("location");
    server
        .request(POST, &headers, JSON, incomplete.to_string(), 400)
        .await;
    let mut other = edit.clone();
    other["bottle"] = "f".repeat(32).into();
    other["revision"] = "1".into();
    server
        .request(POST, &headers, JSON, other.to_string(), 409)
        .await;
    server.request(POST, &headers, JSON, &body, 303).await;
    server.request(POST, &headers, JSON, &body, 409).await;
    server.send(GET, &read, "", 409).await;
    let next = "9007199254740994";
    let saved = server.send(GET, &read.replace(rev, next), "", 200).await;
    assert_eq!(
        details(&saved),
        json!({"purchase_date":"2020-02-29","cost_minor":"0","currency":"JPY","location":"A <B> & C\r\nShelf\u{feff}\u{85} end"})
    );
    let blanks = json!({"purchase_date":"","cost_minor":"","currency":"","location":""});
    let mut clear = blanks.clone();
    for field in ["csrf", "confirm", "bottle"] {
        clear[field] = edit[field].clone();
    }
    clear["revision"] = next.into();
    server
        .request(POST, &headers, JSON, clear.to_string(), 303)
        .await;
    let empty = server
        .send(GET, &read.replace(rev, "9007199254740995"), "", 200)
        .await;
    assert_eq!(details(&empty), blanks);
    let rows: Vec<(i64, i64, Option<String>)> =
        sqlx::query_as("SELECT revision,remaining_ml,location FROM bottle ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        rows,
        [
            (9007199254740995, 500, None),
            (1, 600, Some("Other".into()))
        ]
    );
    pool.close().await;
}

#[tokio::test]
async fn contents_correction_is_private_confirmed_and_revision_checked() {
    legacy_ui!(contents_correction_is_private_confirmed_and_revision_checked);
    const POST: &str = "POST /owner/contents";
    const JSON: &str = "application/json";
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let mut server = Server::with_pool(dir, pool.clone()).await;
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location,revision,archive_at) VALUES
         (zeroblob(16),zeroblob(16),700,700,'sealed','First',9007199254740993,NULL),
         (x'ffffffffffffffffffffffffffffffff',zeroblob(16),500,500,'opened','Second',1,CURRENT_TIMESTAMP);",
    ).execute(&pool).await.unwrap();
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let filters = serde_json::json!({"csrf":csrf,"search":"","kind":"","location":"","tag":"","status":"","sort":"name","archived":true});
    server.filters(&headers, &filters.to_string(), 303).await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(page.contains("Second") && page.contains("First"));
    assert_eq!(page.matches("Edit contents</button>").count(), 1);
    assert_eq!(page.matches("Edit purchase</button>").count(), 1);
    assert!(page.contains(
        r#"data-contents="00000000000000000000000000000000" data-revision="9007199254740993""#
    ));
    assert!(page.contains("/owner/contents.js") && page.contains("Review changes"));
    let script = server.send("GET /owner/contents.js", "", "", 200).await;
    assert!(script.contains("text/javascript") && !script.contains(csrf));
    let change = serde_json::json!({"csrf":csrf,"confirm":true,"bottle":"0".repeat(32),"revision":"9007199254740993","capacity_ml":750,"remaining_ml":123,"status":"opened"});
    let body = change.to_string();
    server
        .request(POST, &server.origin(), JSON, &body, 401)
        .await;
    server.request(POST, &cookie, JSON, &body, 403).await;
    server.send(POST, &headers, &body, 415).await;
    server
        .request(POST, &headers, JSON, " ".repeat(1025), 413)
        .await;
    for (field, value, status) in [
        ("csrf", "incorrect".into(), 403),
        ("confirm", false.into(), 422),
        ("revision", "9007199254740992".into(), 409),
        ("revision", "01".into(), 422),
        ("bottle", "bad".into(), 422),
        ("bottle", "a".repeat(32).into(), 404),
        ("status", "unknown".into(), 422),
        ("status", "sealed".into(), 422),
        ("status", "finished".into(), 422),
        ("remaining_ml", 0.into(), 422),
        ("remaining_ml", 751.into(), 422),
        ("capacity_ml", 0.into(), 422),
        ("capacity_ml", 4294967296_u64.into(), 400),
        ("location", "Changed".into(), 400),
    ] {
        let mut bad = change.clone();
        bad[field] = value;
        server
            .request(POST, &headers, JSON, bad.to_string(), status)
            .await;
    }
    let mut archived = change.clone();
    archived["bottle"] = "f".repeat(32).into();
    archived["revision"] = "1".into();
    server
        .request(POST, &headers, JSON, archived.to_string(), 409)
        .await;
    let saved = server.request(POST, &headers, JSON, &body, 303).await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    server.request(POST, &headers, JSON, &body, 409).await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(
        page.contains("Opened · 123 of 750 mL")
            && page.contains("Archived · Opened · 500 of 500 mL")
    );
    // Reopen the same store with a new owner session, not just another connection.
    pool.close().await;
    let dir = std::mem::replace(&mut server.dir, tempfile::tempdir().unwrap());
    drop(server);
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let fresh = server.login().await;
    let page = server.send("GET /owner/collection", &fresh, "", 200).await;
    assert!(page.contains("Opened · 123 of 750 mL") && !page.contains("Second"));
    assert!(page.contains(
        r#"data-contents="00000000000000000000000000000000" data-revision="9007199254740994""#
    ));
    let origin = server.origin();
    server
        .request(POST, &format!("{origin}{cookie}"), JSON, &body, 401)
        .await;
    let headers = format!("{origin}{fresh}");
    server.request(POST, &headers, JSON, &body, 403).await;
    let mut stale = change;
    stale["csrf"] = csrf_value(&page).into();
    server
        .request(POST, &headers, JSON, stale.to_string(), 409)
        .await;
    let history: Vec<(i64,i64,String)> = sqlx::query_as("SELECT revision,remaining_ml,location FROM bottle_history WHERE bottle_id=zeroblob(16) UNION ALL SELECT revision,remaining_ml,location FROM bottle WHERE id=zeroblob(16) ORDER BY revision").fetch_all(&pool).await.unwrap();
    assert_eq!(
        history,
        [
            (9007199254740993, 700, "First".into()),
            (9007199254740994, 123, "First".into())
        ]
    );
    pool.close().await;
}

#[tokio::test]
async fn draft_link_guard_is_served_on_bottle_entry_and_collection() {
    legacy_ui!(draft_link_guard_is_served_on_bottle_entry_and_collection);
    const ASSET: &str = r#"<script defer src="/owner/draft-links.js"></script>"#;
    const TEMPLATE: &str = include_str!("../src/web/owner/draft-links.html");
    let server = Server::start().await;
    let cookie = server.login().await;
    for route in ["GET /owner/new", "GET /owner/collection"] {
        let page = server.send(route, &cookie, "", 200).await;
        let (main_page, after_main) = page.rsplit_once("</main>").unwrap();
        let (head, _) = main_page.split_once("</head>").unwrap();
        assert!(head.contains(r#"<html lang="en">"#), "{route}");
        assert!(head.contains(ASSET));
        assert_eq!(page.matches(ASSET).count(), 1);
        assert!(!main_page.contains(TEMPLATE));
        assert!(after_main.trim_start().starts_with(TEMPLATE));
        assert!(!page.contains("{draft_links}"));
    }
    let response = server
        .send("GET /owner/draft-links.js", &cookie, "", 200)
        .await;
    let (headers, js) = response.split_once("\r\n\r\n").unwrap();
    assert!(headers.contains("content-type: text/javascript; charset=utf-8"));
    assert_eq!(js, include_str!("../src/web/owner/draft-links.js"));
}

#[tokio::test]
async fn photo_controls_distinguish_purchases_without_public_image_urls() {
    legacy_ui!(photo_controls_distinguish_purchases_without_public_image_urls);
    let server = Server::start().await;
    let cookie = server.login().await;
    let empty = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(!empty.contains("/owner/photo.js") && !empty.contains("id=\"photo-template\""));
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,brand) VALUES(x'11111111111111111111111111111111','Sample <Rye>','A  & B');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location,revision) VALUES
         (zeroblob(16),x'11111111111111111111111111111111',700,700,'sealed','<Shelf>  A' || char(10) || 'Upper & lower',1),
         (x'ffffffffffffffffffffffffffffffff',x'11111111111111111111111111111111',700,700,'sealed','<Shelf>  A' || char(10) || 'Upper & lower',9007199254740993);",
    ).execute(&pool).await.unwrap();
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(page.contains(r#"<script type="module" src="/owner/photo.js"></script>"#));
    assert_eq!(
        page.matches(r#"<dialog aria-labelledby="photo-title""#)
            .count(),
        1
    );
    assert!(page.contains(r#"<label for="photo-file""#));
    assert!(page.contains(r#"type="file" accept="image/png""#));
    assert!(page.contains(r#"id="photo-save" disabled"#));
    assert!(page.contains(r#"<canvas role="img""#));
    assert!(!page.contains("<img") && !page.contains("/owner/photo?"));
    assert_twin_card_actions(&page, 9007199254740993, false);
    let csrf = csrf_value(&page);
    let script = server.send("GET /owner/photo.js", "", "", 200).await;
    assert!(script.contains("text/javascript") && !script.contains(csrf));

    let headers = format!("{}{cookie}", server.origin());
    let archive = serde_json::json!({
        "csrf":csrf, "confirm":true, "bottle":"f".repeat(32),
        "revision":"9007199254740993", "action":"archive"
    });
    server
        .request(
            "POST /owner/archive",
            &headers,
            "application/json",
            archive.to_string(),
            303,
        )
        .await;
    let filters = serde_json::json!({
        "csrf":csrf, "search":"", "kind":"", "location":"", "tag":"", "status":"", "sort":"name", "archived":true
    });
    server.filters(&headers, &filters.to_string(), 303).await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_twin_card_actions(&page, 9007199254740994, true);
    pool.close().await;
}

fn assert_twin_card_actions(page: &str, twin_revision: i64, twin_archived: bool) {
    let cards: Vec<_> = page.split(r#"<li class="bottle-card">"#).skip(1).collect();
    assert_eq!(cards.len(), 2);
    for (index, (card, (id, revision, archived))) in cards
        .into_iter()
        .zip([(0, 1, false), (u128::MAX, twin_revision, twin_archived)])
        .enumerate()
    {
        let card = card.split_once("</li>").unwrap().0;
        let prefix = if archived { "Archived · " } else { "" };
        let location = "&lt;Shelf&gt;  A\nUpper &amp; lower";
        assert!(card.starts_with(&format!(
            r#"<div id="release-{index}"><h2>Sample &lt;Rye&gt;</h2><p>A  &amp; B</p><p class="bottle-id">Release ID: 11111111111111111111111111111111</p></div><div id="details-{index}"><p id="volume-{index}">{prefix}Sealed · 700 of 700 mL remaining (100%)</p>"#
        )), "card {index} starts with its own release and contents");
        assert!(card.contains(&format!(r#"<p class="bottle-id">Bottle ID: {id:032x}</p>"#)));
        assert!(card.contains(&format!(
            r#"<p id="location-{index}">Location: {location}</p>"#
        )));
        assert!(card.contains(&format!(
            r#"id="photo-{index}" aria-labelledby="photo-{index} release-{index} volume-{index} bottle-ref-{index} location-{index}" aria-haspopup="dialog" data-bottle="{id:032x}" data-revision="{revision}" data-archived="{archived}">Bottle photo</button>"#
        )));
        assert!(card.contains(&format!(
            r#"id="tasting-history-{index}" aria-labelledby="tasting-history-{index} release-{index} volume-{index} bottle-ref-{index} location-{index}" data-tasting-history="{id:032x}" data-revision="{revision}">Tasting history</button>"#
        )));
        for target in [
            "photo",
            "tasting-history",
            "release",
            "details",
            "volume",
            "bottle-ref",
            "location",
        ] {
            assert_eq!(
                page.matches(&format!(r#"id="{target}-{index}""#)).count(),
                1
            );
        }
        let (action, label) = if archived {
            ("restore", "Restore bottle")
        } else {
            ("archive", "Archive bottle")
        };
        assert!(card.contains(&format!(
            r#"id="archive-{index}" aria-labelledby="archive-{index} release-{index} volume-{index} bottle-ref-{index} location-{index}" data-archive="{id:032x}" data-revision="{revision}" data-action="{action}">{label}</button>"#
        )));
        assert!(card.contains(&format!(
            r#"id="another-{index}" aria-labelledby="another-{index} release-{index}" data-release="11111111111111111111111111111111" data-revision="1">Add another of this release</button>"#
        )));
    }
}

#[tokio::test]
async fn photo_read_returns_only_verified_current_png() {
    use caskhead::{
        application::{BottleChange, bottle_photo, change_bottle, duplicate_bottle},
        domain::BottleId,
    };
    const GET: &str = "GET /owner/photo";
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
        INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
        VALUES(zeroblob(16),zeroblob(16),700,700,'sealed');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let target = format!("X-Caskhead-Bottle: {:032x}\r\n", 0);
    let headers = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\n{target}");
    for (bad, status) in [
        (headers.replace(&cookie, ""), 401),
        (headers.replace(csrf, "wrong"), 403),
        (format!("{headers}X-Caskhead-Csrf: {csrf}\r\n"), 403),
        (format!("{headers}{target}"), 400),
        (headers.replace(&target, ""), 400),
        (headers.replace(&"0".repeat(32), "../x"), 422),
        (
            headers.replace(&target, &format!("X-Caskhead-Bottle: {:032x}\r\n", 1)),
            404,
        ),
    ] {
        server.send(GET, &bad, "", status).await;
    }
    server
        .send("GET /owner/photo?file=x", &headers, "", 400)
        .await;
    let empty = server.send(GET, &headers, "", 204).await;
    assert!(empty.contains("x-caskhead-revision: 1\r\n"));
    let mut png = Vec::new();
    png::Encoder::new(&mut png, 1, 1)
        .write_header()
        .unwrap()
        .write_image_data(&[42])
        .unwrap();
    let upload = format!("{}{headers}X-Caskhead-Revision: 1\r\n", server.origin());
    server
        .request("POST /owner/photo", &upload, "image/png", &png, 303)
        .await;
    let first = BottleId([0; 16]);
    let expected = bottle_photo(&pool, first, 2).await.unwrap().unwrap();
    // Hold the actual response bytes in-process, independent of how fast a
    // particular platform can drain its TCP buffers. The listener shares the
    // router's transfer slot. A stale replay must not even reach revision checks.
    let held = hold_download(&server, &cookie, csrf).await;
    assert_eq!(held.as_ref(), expected.as_slice());
    server.send(GET, &headers, "", 429).await;
    server
        .request("POST /owner/photo", &upload, "image/png", &png, 429)
        .await;
    drop(held);
    assert_current_png(&server, &headers, csrf, 2, &expected).await;
    server
        .request("POST /owner/photo", &upload, "image/png", &png, 409)
        .await;

    // The photo belongs to a purchase, not its release. Opening the original
    // advances its response revision even though the photo bytes do not change.
    duplicate_bottle(&pool, first, 2, BottleId([1; 16]), Default::default())
        .await
        .unwrap();
    let other = headers.replace(
        &target,
        &format!("X-Caskhead-Bottle: {}\r\n", "01".repeat(16)),
    );
    let empty = server.send(GET, &other, "", 204).await;
    assert!(empty.contains("x-caskhead-revision: 1\r\n"));
    change_bottle(&pool, first, 2, BottleChange::Open)
        .await
        .unwrap();
    assert_current_png(&server, &headers, csrf, 3, &expected).await;
    let file = std::fs::read_dir(server.dir.path().join("photos"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(file, b"private sample").unwrap();
    let failed = server.send(GET, &headers, "", 500).await;
    assert!(!failed.contains("private sample") && !failed.contains("x-caskhead-revision"));
    pool.close().await;
}

async fn hold_download(server: &Server, cookie: &str, csrf: &str) -> axum::body::Bytes {
    use axum::{body, http::Request};
    use hyper::service::Service;
    use hyper_util::service::TowerToHyperService;

    let request = Request::get("/owner/photo")
        .header("host", server.addr.to_string())
        .header(
            "cookie",
            cookie.strip_prefix("Cookie: ").unwrap().trim_end(),
        )
        .header("x-caskhead-csrf", csrf)
        .header("x-caskhead-bottle", "0".repeat(32))
        .body(body::Body::empty())
        .unwrap();
    let response = TowerToHyperService::new(server.router.clone())
        .call(request)
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    body::to_bytes(response.into_body(), caskhead::media::MAX_PHOTO_BYTES)
        .await
        .unwrap()
}

async fn assert_current_png(
    server: &Server,
    headers: &str,
    csrf: &str,
    revision: i64,
    expected: &[u8],
) {
    let mut conn = TcpStream::connect(server.addr).await.unwrap();
    let request = format!(
        "GET /owner/photo HTTP/1.1\r\nHost: {}\r\n{headers}Connection: close\r\n\r\n",
        server.addr
    );
    conn.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    timeout(Duration::from_secs(5), conn.read_to_end(&mut response))
        .await
        .unwrap()
        .unwrap();
    let boundary = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let head = std::str::from_utf8(&response[..boundary]).unwrap();
    assert!(head.starts_with("HTTP/1.1 200 "));
    for header in [
        "content-type: image/png",
        &format!("x-caskhead-revision: {revision}"),
        "cache-control: no-store",
        "x-content-type-options: nosniff",
    ] {
        assert!(head.contains(&format!("{header}\r\n")));
    }
    assert!(!head.contains(csrf) && !head.contains("filename"));
    assert_eq!(&response[boundary..], expected);
}

#[tokio::test]
async fn photo_read_rechecks_logout_after_database_wait() {
    logout_during_bottle_read("GET /owner/photo", "").await;
}

#[tokio::test]
async fn acquisition_rechecks_logout_after_database_wait() {
    logout_during_bottle_read("GET /owner/acquisition", "X-Caskhead-Revision: 1\r\n").await;
}

#[tokio::test]
async fn shared_release_rechecks_logout_after_database_wait() {
    logout_during_bottle_read(
        "GET /owner/release",
        "X-Caskhead-Release: 00000000000000000000000000000000\r\nX-Caskhead-Revision: 1\r\n",
    )
    .await;
}

async fn logout_during_bottle_read(route: &str, extra: &str) {
    let reply =
        logout_during_owner_read(route, &format!("X-Caskhead-Bottle: {:032x}\r\n{extra}", 0)).await;
    assert!(!reply.contains("x-caskhead-revision"));
    assert!(!reply.contains("purchase_date"));
    assert!(!reply.contains("\"notes\""));
}

async fn logout_during_owner_read(route: &str, extra: &str) -> String {
    let (server, started, resume) = paused_collection().await;
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let headers = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\n{extra}");
    let read = server.send(route, &headers, "", 401);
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
    assert!(!reply.contains(csrf));
    reply
}

#[tokio::test]
async fn photo_upload_checks_access_replay_and_restart() {
    legacy_ui!(photo_upload_checks_access_replay_and_restart);
    use caskhead::{
        application::{bottle, bottle_photo, bottle_revision},
        domain::BottleId,
        storage,
    };
    const POST: &str = "POST /owner/photo";
    const PNG: &str = "image/png";
    const ID: &str = "4216a803f80e46b18b70f45356a22103";
    let id = BottleId(0x4216a803_f80e_46b1_8b70_f45356a22103_u128.to_be_bytes());
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
        INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
        VALUES(x'4216a803f80e46b18b70f45356a22103',zeroblob(16),700,700,'sealed');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 2, 1);
    encoder
        .add_text_chunk("Comment".into(), "private sample".into())
        .unwrap();
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[1, 2])
        .unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let origin = server.origin();
    let target = format!("X-Caskhead-Bottle: {ID}\r\nX-Caskhead-Revision: 1\r\n");
    let access = format!("{origin}{cookie}X-Caskhead-Csrf: {csrf}\r\n");
    let headers = format!("{access}{target}");
    for (bad, code) in [
        (format!("{origin}{target}"), 401),
        (headers.replace(&origin, ""), 403),
        (headers.replace(csrf, "invalid"), 403),
        (format!("{headers}X-Caskhead-Csrf: {csrf}\r\n"), 403),
        (format!("{headers}{target}"), 400),
        (format!("{headers}Content-Encoding: gzip\r\n"), 415),
        (headers.replace(ID, "../bad"), 422),
        (headers.replace("Revision: 1", "Revision: 01"), 422),
        (headers.replace(ID, &"0".repeat(32)), 404),
    ] {
        server.request(POST, &bad, PNG, &png, code).await;
    }
    server
        .request(POST, &headers, "text/plain", &png, 415)
        .await;
    for bad in [b"<svg>private sample</svg>".as_slice(), &png[..24]] {
        let reply = server.request(POST, &headers, PNG, bad, 422).await;
        assert!(!reply.contains("private sample") && !reply.contains(csrf));
    }
    let original = bottle(&pool, id).await.unwrap();
    assert_eq!(original.revision, 1);
    let saved = server.request(POST, &headers, PNG, &png, 303).await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    let saved_bottle = bottle(&pool, id).await.unwrap();
    assert_eq!(saved_bottle.revision, 2);
    let saved_png = bottle_photo(&pool, id, 2).await.unwrap().unwrap();
    server.request(POST, &headers, PNG, &png, 409).await;
    let replacement = format!("{access}X-Caskhead-Bottle: {ID}\r\nX-Caskhead-Revision: 2\r\n");
    server
        .request(POST, &replacement, PNG, &png[..24], 422)
        .await;
    pool.close().await;
    server.task.abort();
    let pool = storage::open(server.dir.path()).await.unwrap();
    assert_eq!(bottle(&pool, id).await.unwrap(), saved_bottle);
    let history: Vec<i64> = sqlx::query_scalar(
        "SELECT revision FROM bottle_history WHERE bottle_id = ? ORDER BY revision",
    )
    .bind(id.0)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(history, [1]);
    assert_eq!(bottle_revision(&pool, id, 1).await.unwrap(), original);
    assert!(bottle_photo(&pool, id, 1).await.unwrap().is_none());
    let image = bottle_photo(&pool, id, 2).await.unwrap().unwrap();
    assert_eq!(image, saved_png);
    let files = std::fs::read_dir(server.dir.path().join("photos")).unwrap();
    assert_eq!(files.count(), 1);
    assert!(image.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(
        !image
            .windows(b"private sample".len())
            .any(|w| w == b"private sample")
    );
    pool.close().await;
}

async fn begin_upload(server: &Server, headers: &str, framing: &str) -> TcpStream {
    let mut conn = TcpStream::connect(server.addr).await.unwrap();
    let request = format!(
        "POST /owner/photo HTTP/1.1\r\nHost: {}\r\n{headers}Content-Type: image/png\r\nExpect: 100-continue\r\n{framing}\r\nConnection: close\r\n\r\n",
        server.addr
    );
    conn.write_all(request.as_bytes()).await.unwrap();
    conn
}

async fn upload_response(mut conn: TcpStream, expected: u16) {
    let mut response = String::new();
    timeout(Duration::from_secs(7), conn.read_to_string(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert!(
        response.starts_with(&format!("HTTP/1.1 {expected} ")),
        "expected {expected}, got {}",
        response.lines().next().unwrap_or_default()
    );
    assert!(response.contains("cache-control: no-store"));
}

#[tokio::test]
async fn photo_upload_limits_declared_and_streamed_bytes() {
    let server = Server::start().await;
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let headers = format!(
        "{}{cookie}X-Caskhead-Csrf: {}\r\nX-Caskhead-Bottle: {:032x}\r\nX-Caskhead-Revision: 1\r\n",
        server.origin(),
        csrf_value(&page),
        1
    );
    let limit = 10 * 1024 * 1024;
    let length = format!("Content-Length: {}", limit + 1);
    upload_response(begin_upload(&server, &headers, &length).await, 413).await;
    for (size, expected) in [(limit, 422), (limit + 1, 413)] {
        let mut conn = begin_upload(&server, &headers, "Transfer-Encoding: chunked").await;
        wait_for_continue(&mut conn).await;
        let mut chunk = format!("1\r\nA\r\n{:x}\r\n", size - 1).into_bytes();
        chunk.resize(chunk.len() + size - 1, 0);
        chunk.extend_from_slice(b"\r\n0\r\n\r\n");
        conn.write_all(&chunk).await.unwrap();
        upload_response(conn, expected).await;
    }
}

async fn wait_for_continue(conn: &mut TcpStream) {
    const EXPECTED: &[u8] = b"HTTP/1.1 100 Continue\r\n\r\n";
    let mut response = [0; EXPECTED.len()];
    timeout(Duration::from_secs(5), conn.read_exact(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&response, EXPECTED);
}

#[tokio::test]
async fn photo_upload_reserves_before_buffering_and_rechecks_logout() {
    let server = Server::start().await;
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let access = format!("{}{cookie}", server.origin());
    let headers = format!(
        "{access}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {:032x}\r\nX-Caskhead-Revision: 1\r\n",
        1
    );
    let mut png = Vec::new();
    png::Encoder::new(&mut png, 1, 1)
        .write_header()
        .unwrap()
        .write_image_data(&[0])
        .unwrap();
    let length = format!("Content-Length: {}", png.len());
    upload_response(begin_upload(&server, &server.origin(), &length).await, 401).await;
    upload_response(begin_upload(&server, &access, &length).await, 403).await;
    let mut first = begin_upload(&server, &headers, &length).await;
    // HTTP 100 confirms admission without races or sleeps. Hold the body back.
    wait_for_continue(&mut first).await;
    upload_response(begin_upload(&server, &headers, &length).await, 429).await;
    server.send("GET /owner/photo", &headers, "", 429).await;
    server
        .send("POST /owner/logout", &access, &format!("csrf={csrf}"), 303)
        .await;
    first.write_all(&png).await.unwrap();
    upload_response(first, 401).await;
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
