//! Exercise the configured snapshot through the real owner HTTP listener.
use super::{Server, csrf_value};
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf, process::Command};

const PATH: &str = "POST /owner/ui/catalog";
const ENV: &str = "CASKHEAD_CATALOG";
const CHILD: &str = "CASKHEAD_TEST_REGISTRY_CHILD";
const BROWSE: &str = r#"{"q":"","page":1}"#;

fn fixture() -> Value {
    let sources = json!([
        {"id":"gsi","title":"Fictional GSI","url":"https://example.org/gsi","license":"CC0-1.0","changes":"Synthetic"},
        {"id":"iowa","title":"Fictional Iowa","url":"https://example.org/iowa","license":"CC0-1.0","changes":"Synthetic"}
    ]);
    let entries: Vec<_> = (0..12)
        .map(|n| {
            let source = if n < 11 { "gsi" } else { "iowa" };
            json!({"id":format!("{source}:amber-{n:02}"), "source":source,
                "family":format!("{source}:amber"), "name":"Amber", "brand":"Fable",
                "kind":"Rye", "distillery":"Échantillon", "batch":if n < 10 { "17" } else { "7" },
                "package_ml":if n == 11 { 700 } else { 750 },
                "gtin14":if n == 10 || n == 11 { Some("00000000000116") } else { None },
                "year":if n == 0 { None } else { Some(2024) },
                "cask":null, "mash_bill":null, "template":false,
                "age_years":0, "abv_bp":0})
        })
        .collect();
    json!({"format":"spirits-registry/v1","version":"2026.12.1","sources":sources,"entries":entries})
}

#[tokio::test]
async fn owner_registry_search_is_private_read_only_and_optional() {
    // Isolate env and fixture from the rest of the integration suite.
    if env::var_os(CHILD).is_none() {
        let path = tempfile::tempdir().unwrap();
        let file = path.path().join("catalog.json");
        fs::write(&file, fixture().to_string()).unwrap();
        let result = Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "registry::owner_registry_search_is_private_read_only_and_optional",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env(ENV, &file)
            .env_remove("CASKHEAD_UI")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&result.stdout);
        assert!(
            result.status.success() && stdout.contains("1 passed; 0 failed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&result.stderr)
        );
        return;
    }

    let file = PathBuf::from(env::var_os(ENV).unwrap());
    let server = Server::start().await;
    let origin = server.origin();
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&account);
    let auth = format!("{origin}{cookie}X-Caskhead-Csrf: {csrf}\r\n");
    let no_csrf = format!("{origin}{cookie}");
    for (headers, status) in [
        (origin.clone(), 401),
        (no_csrf.clone(), 403),
        (format!("{no_csrf}X-Caskhead-Csrf: wrong\r\n"), 403),
        (format!("{auth}X-Caskhead-Csrf: {csrf}\r\n"), 403),
        (
            format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nOrigin: http://evil.invalid\r\n"),
            403,
        ),
        (format!("{auth}Host: evil.invalid\r\n"), 400),
        (format!("{auth}Content-Encoding: gzip\r\n"), 415),
    ] {
        server
            .request(PATH, &headers, "application/json", BROWSE, status)
            .await;
    }
    server.request(PATH, &auth, "text/plain", BROWSE, 415).await;
    server
        .request(
            &format!("{PATH}?q=amber"),
            &auth,
            "application/json",
            BROWSE,
            400,
        )
        .await;
    for invalid in [
        r#"["amber",1]"#,
        r#"{"page":1}"#,
        r#"{"q":"amber"}"#,
        r#"{"q":null,"page":1}"#,
        r#"{"q":"","page":0}"#,
        r#"{"q":"","page":4001}"#,
        r#"{"q":"","page":1.0}"#,
        r#"{"q":"","page":"1"}"#,
        r#"{"q":"","page":1,"extra":0}"#,
        r#"{"q":"","page":2,"page":1}"#,
        r#"{"q":"","page":1,"year":999}"#,
        r#"{"q":"","page":1,"year":10000}"#,
        r#"{"q":"","page":1,"year":"2024"}"#,
        r#"{"q":"","page":1,"year":2024.0}"#,
        r#"{"q":"","page":1,"year":false}"#,
        r#"{"q":"","page":1,"year":null,"year":2024}"#,
        r#"{"q":"","page":1,"package_ml":0}"#,
        r#"{"q":"","page":1,"package_ml":100001}"#,
        r#"{"q":"","page":1,"package_ml":-1}"#,
        r#"{"q":"","page":1,"package_ml":"750"}"#,
        r#"{"q":"","page":1,"package_ml":750.0}"#,
        r#"{"q":"","page":1,"package_ml":true}"#,
        r#"{"q":"","page":1,"package_ml":750,"package_ml":750}"#,
        r#"{"q":"","page":1,"vintage":2024}"#,
        r#"{"q":"","page":1}{}"#,
        &json!({"q": "é".repeat(65), "page": 1}).to_string(),
        &" ".repeat(2048),
    ] {
        server
            .request(PATH, &auth, "application/json", invalid, 400)
            .await;
    }

    let before = fixture();
    assert_eq!(
        search(&server, &auth, " \t", 1).await,
        json!({
            "version":before["version"], "sources":before["sources"],
            "entries":before["entries"].as_array().unwrap()[..10], "total":12, "page":1
        })
    );
    assert_eq!(
        search(&server, &auth, "ÉCHANTILLON 7 aMbEr RYE fable", 2).await,
        json!({
            "version":before["version"], "sources":before["sources"],
            "entries":before["entries"].as_array().unwrap()[10..], "total":12, "page":2
        })
    );
    let exact = search(&server, &auth, " 00000116 ", 1).await;
    assert_eq!(exact["total"], 2);
    assert_eq!(
        exact["entries"],
        json!(before["entries"].as_array().unwrap()[10..])
    );
    assert_eq!(search(&server, &auth, "00000000000116", 1).await, exact);
    check_catalog_filters(&server, &auth, &exact).await;
    for q in ["amber unknown", "gsi", "É".repeat(64).as_str(), "00000117"] {
        assert_eq!(search(&server, &auth, q, 1).await["total"], 0);
    }
    assert_eq!(search(&server, &auth, "", 4000).await["entries"], json!([]));

    // A loaded snapshot is immutable for this owner router; no per-request disk access.
    fs::remove_file(&file).unwrap();
    assert_eq!(search(&server, &auth, "00000116", 1).await["total"], 2);
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    for statement in [
        "select count(*) from release",
        "select count(*) from bottle",
    ] {
        assert_eq!(
            sqlx::query_scalar::<_, i64>(statement)
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
    }
    let compare = format!("{auth}X-Caskhead-Compare: 1\r\n");
    for (headers, status) in [
        (format!("{origin}X-Caskhead-Compare: 1\r\n"), 401),
        (format!("{no_csrf}X-Caskhead-Compare: 1\r\n"), 403),
        (format!("{compare}X-Caskhead-Compare: 1\r\n"), 400),
    ] {
        server
            .request(PATH, &headers, "application/json", BROWSE, status)
            .await;
    }
    compare_private_labels(&server, &pool, &compare, &exact).await;
    assert_eq!(search(&server, &auth, "00000116", 1).await, exact);
    server
        .send("POST /owner/logout", &no_csrf, &format!("csrf={csrf}"), 303)
        .await;
    server
        .request(PATH, &auth, "application/json", BROWSE, 401)
        .await;

    server
        .request(PATH, &compare, "application/json", BROWSE, 401)
        .await;
    unavailable_allows_manual_entry().await; // Configured path not found.
    fs::write(&file, "this is not a catalog").unwrap();
    unavailable_allows_manual_entry().await; // Invalid file is not a startup failure.
}

async fn check_catalog_filters(server: &Server, auth: &str, exact: &Value) {
    let nulls = json!({"q":"00000116","page":1,"year":null,"package_ml":null});
    assert_eq!(&search_request(server, auth, nulls).await, exact);
    for (year, size) in [(1000, 1), (9999, 100_000)] {
        let bounds = json!({"q":"","page":1,"year":year,"package_ml":size});
        assert_eq!(search_request(server, auth, bounds).await["total"], 0);
    }
    // Excluding the first row shifts the page boundary without changing order.
    let browse = json!({"q":"","page":2,"year":2024});
    let second = search_request(server, auth, browse).await;
    assert_eq!(second["total"], 11);
    assert_eq!(second["page"], 2);
    assert_eq!(second["entries"], json!([exact["entries"][1]]));
    let text = json!({"q":"amber","page":1,"year":2024,"package_ml":750});
    let first = search_request(server, auth, text).await;
    assert_eq!(first["total"], 10);
    assert_eq!(first["entries"][0]["id"], "gsi:amber-01");
    assert_eq!(first["entries"][9]["id"], "gsi:amber-10");
    let code = json!({"q":"00000116","page":1,"year":2024});
    assert_eq!(&search_request(server, auth, code).await, exact);
    for q in ["unknown", "00000117"] {
        let miss = json!({"q":q,"page":1,"year":2024,"package_ml":700});
        assert_eq!(search_request(server, auth, miss).await["total"], 0);
    }
}

async fn compare_private_labels(
    server: &Server,
    pool: &sqlx::SqlitePool,
    headers: &str,
    plain: &Value,
) {
    sqlx::raw_sql("INSERT INTO release(id,name,batch,notes) VALUES(zeroblob(16),' AMBER ','7','private');
        INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status) VALUES(zeroblob(16),zeroblob(16),750,750,'sealed');
        INSERT INTO wishlist(id,draft_name,priority,notes) VALUES(zeroblob(16),'Amber · Batch 7','normal','private');")
        .execute(pool).await.unwrap();
    // Neither GTIN collision wins. No stored label, note or private identifier in the reply.
    let mut expected = plain.clone();
    let both = json!({"shelf":true,"wish":true,"conflict":false});
    expected["comparison"] = json!([both, both]);
    assert_eq!(search(server, headers, "00000116", 1).await, expected);
    // The 700 mL result is compared against all labels, including the 750 mL purchase.
    for q in ["", "00000116"] {
        let body = json!({"q":q,"page":1,"year":2024,"package_ml":700});
        let filtered = search_request(server, headers, body).await;
        assert_eq!(filtered["entries"], json!([plain["entries"][1]]));
        assert_eq!(filtered["total"], 1);
        assert_eq!(filtered["comparison"], json!([both]));
    }
    sqlx::raw_sql(
        "UPDATE release SET batch='007', revision=revision+1;
        INSERT INTO wishlist_conversion(wish_id,bottle_id) VALUES(zeroblob(16),zeroblob(16));",
    )
    .execute(pool)
    .await
    .unwrap();
    let conflict = json!({"shelf":false,"wish":false,"conflict":true});
    expected["comparison"] = json!([conflict, conflict]);
    assert_eq!(search(server, headers, "00000116", 1).await, expected);
    sqlx::raw_sql(
        "UPDATE bottle SET archive_at=CURRENT_TIMESTAMP, revision=revision+1;
        UPDATE release SET batch='7', revision=revision+1;
        INSERT INTO wishlist(id,release_id,priority) VALUES(randomblob(16),zeroblob(16),'normal');",
    )
    .execute(pool)
    .await
    .unwrap();
    let wished = json!({"shelf":false,"wish":true,"conflict":false});
    expected["comparison"] = json!([wished, wished]);
    assert_eq!(search(server, headers, "00000116", 1).await, expected);
    sqlx::query(
        "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<500)
        INSERT INTO wishlist(id,draft_name,priority) SELECT randomblob(16),'Other','normal' FROM n",
    )
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(&search(server, headers, "00000116", 1).await, plain);
}

async fn search(server: &Server, auth: &str, q: &str, page: u16) -> Value {
    search_request(server, auth, json!({"q":q,"page":page})).await
}

async fn search_request(server: &Server, auth: &str, request: Value) -> Value {
    let reply = server
        .request(PATH, auth, "application/json", request.to_string(), 200)
        .await;
    let (head, body) = reply.split_once("\r\n\r\n").unwrap();
    assert!(head.contains("content-type: application/json"));
    assert!(!head.contains("access-control-allow-origin"));
    serde_json::from_str(body).unwrap()
}

#[tokio::test]
async fn reviewed_edition_is_created_once_only_on_a_new_release() {
    const POST: &str = "POST /owner/new";
    const JSON: &str = "application/json";
    let server = Server::start().await;
    let cookie = server.login().await;
    let form = server.send("GET /owner/new", &cookie, "", 200).await;
    let csrf = csrf_value(&form);
    let draft = form_draft(&form);
    let release = &draft[..32];
    let headers = format!("{}{cookie}", server.origin());
    let entry = json!({"csrf":csrf,"confirm":true,"draft":draft,"capacity_ml":750,
        "name":"Example Amber","brand":"Example","location":"Shelf","kind":"Rye",
        "age_years":0,"abv_bp":4525,"batch":"007","release_year":2024,
        "mash_bill":"Corn & rye","cask":"New oak"});
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    for (key, value, code) in [
        ("confirm", json!(false), 422),
        ("csrf", json!("wrong"), 403),
        ("age_years", json!(65536), 400),
        ("age_years", json!(-1), 400),
        ("abv_bp", json!("4525"), 400),
        ("batch", json!(7), 400),
        ("abv_bp", json!(10001), 422),
        ("release_year", json!(0), 422),
        ("release_year", json!(10000), 422),
        ("batch", json!("two\nlines"), 422),
        ("cask", json!("é".repeat(257)), 422),
        ("mash_bill", json!(" "), 422),
        ("distillery_id", json!(release), 400),
        ("gtin14", json!("00000000000116"), 400),
        ("listing", json!("example"), 400),
    ] {
        let mut invalid = entry.clone();
        invalid[key] = value;
        server
            .request(POST, &headers, JSON, invalid.to_string(), code)
            .await;
    }
    assert_eq!(super::entry_counts(&pool).await, (0, 0, 0));
    for code in [303, 409] {
        server
            .request(POST, &headers, JSON, entry.to_string(), code)
            .await;
    }
    for key in [
        "age_years",
        "abv_bp",
        "batch",
        "release_year",
        "mash_bill",
        "cask",
    ] {
        let mut reuse = json!({"csrf":csrf,"confirm":true,"draft":"00000000000040008000000000000003",
            "release":release,"revision":"1","capacity_ml":700,"location":"Second"});
        reuse[key] = entry[key].clone();
        server
            .request(POST, &headers, JSON, reuse.to_string(), 400)
            .await;
    }
    let read = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Release: {release}\r\nX-Caskhead-Revision: 1\r\n"
    );
    let reply = server.send("GET /owner/release", &read, "", 200).await;
    let saved: Value = serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(
        saved,
        json!({"purchases":"1","name":"Example Amber","brand":"Example","kind":"Rye",
        "age_years":"0","abv_bp":"4525","batch":"007","release_year":"2024",
        "mash_bill":"Corn & rye","cask":"New oak","notes":""})
    );
    assert_eq!(super::entry_counts(&pool).await, (1, 1, 0));
    let unrelated: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM distillery), (SELECT count(*) FROM barcode),
                (SELECT count(distillery_id) FROM release)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unrelated, (0, 0, 0));
    pool.close().await;
}

fn form_draft(form: &str) -> &str {
    form.split_once(r#"name="draft" value=""#)
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

async fn unavailable_allows_manual_entry() {
    let server = Server::start().await;
    let origin = server.origin();
    let cookie = server.login().await;
    let form = server.send("GET /owner/new", &cookie, "", 200).await;
    let csrf = csrf_value(&form);
    let auth = format!("{origin}{cookie}X-Caskhead-Csrf: {csrf}\r\n");
    let reply = server
        .request(PATH, &auth, "application/json", BROWSE, 503)
        .await;
    assert!(
        reply.ends_with("\r\n\r\n"),
        "no snapshot or local path details"
    );
    let draft = form_draft(&form);
    let entry = json!({"csrf":csrf,"draft":draft,"confirm":true,
        "name":"Manual Registry Fallback","brand":"","capacity_ml":700,"location":"Shelf"});
    server
        .request(
            "POST /owner/new",
            &auth,
            "application/json",
            entry.to_string(),
            303,
        )
        .await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    let name: String = sqlx::query_scalar("select name from release")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "Manual Registry Fallback");
}
