//! Loopback owner import contract, using only synthetic raw CSV.
use super::Server;
use serde_json::{Value, json};

const PREVIEW: &str = "POST /owner/import/preview";
const COMMIT: &str = "POST /owner/import/commit";
const HEADER: &str = "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes";

fn row(bottle: u128, release: u128, name: &str) -> [String; 20] {
    let id = |n| format!("00000000-0000-0000-0000-{n:012x}");
    [
        id(bottle),
        id(release),
        "".into(),
        name.into(),
        "".into(),
        "".into(),
        "".into(),
        "".into(),
        "".into(),
        "".into(),
        "".into(),
        "750".into(),
        "750".into(),
        "sealed".into(),
        "".into(),
        "".into(),
        "".into(),
        "".into(),
        "[]".into(),
        "".into(),
    ]
}

fn csv(rows: impl IntoIterator<Item = [String; 20]>) -> Vec<u8> {
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    writer.write_record(HEADER.split(',')).unwrap();
    for row in rows {
        writer.write_record(row).unwrap();
    }
    writer.into_inner().unwrap()
}

fn csrf_value(page: &str) -> &str {
    page.split_once("id=\"csv-import\" data-csrf=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

fn json_body(response: &str) -> Value {
    assert!(response.contains("content-type: application/json\r\n"));
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

fn token(report: &Value) -> &str {
    let token = report["token"].as_str().unwrap();
    assert_eq!(token.len(), 64);
    assert!(
        token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    token
}

async fn preview(server: &Server, headers: &str, bytes: &[u8]) -> Value {
    json_body(
        &server
            .request(PREVIEW, headers, "text/csv", bytes, 200)
            .await,
    )
}

async fn commit(
    server: &Server,
    headers: &str,
    bytes: &[u8],
    token: &str,
    policy: &str,
    status: u16,
) -> String {
    let headers = format!(
        "{headers}X-Caskhead-Preview: {token}\r\nX-Caskhead-Duplicates: {policy}\r\nX-Caskhead-Confirm: import\r\n"
    );
    server
        .request(COMMIT, &headers, "text/csv", bytes, status)
        .await
}

async fn counts(pool: &sqlx::SqlitePool) -> (i64, i64) {
    sqlx::query_as("SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM bottle)")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn private_page_and_static_script_keep_credentials_out_of_asset() {
    super::legacy_ui!(private_page_and_static_script_keep_credentials_out_of_asset);
    let server = Server::start().await;
    let denied = server.send("GET /owner/import", "", "", 401).await;
    assert!(!denied.contains("id=\"csv-import\""));
    let cookie = server.login().await;
    let collection = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(collection.contains("href=\"/owner/import\""));
    let page = server.send("GET /owner/import", &cookie, "", 200).await;
    assert!(page.contains("id=\"csv-import\"") && page.contains("/owner/import.js"));
    assert!(page.contains("/owner/draft-links.js"));
    assert!(page.contains(r#"<template id="draft-links-template">"#));
    assert!(page.contains(r#"<html lang="en">"#));
    assert!(page.contains("id=\"import-preview\"") && page.contains("id=\"import-confirm\""));
    let csrf = csrf_value(&page);
    let script = server.send("GET /owner/import.js", "", "", 200).await;
    assert!(script.contains("content-type: text/javascript"));
    assert!(
        script.split_once("\r\n\r\n").unwrap().1 == include_str!("../../src/web/owner/import.js")
    );
    assert!(!script.contains(csrf));
}

#[tokio::test]
async fn preview_is_read_only_and_exact_bytes_require_explicit_one_time_commit() {
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner/import", &cookie, "", 200).await;
    let headers = format!(
        "{}{cookie}X-Caskhead-Csrf: {}\r\n",
        server.origin(),
        csrf_value(&page)
    );
    let bytes = csv([row(1, 10, "Synthetic rye"), row(2, 20, "Synthetic malt")]);
    let altered = bytes.strip_suffix(b"\r\n").unwrap();
    let alternate = preview(&server, &headers, altered).await;
    assert_eq!(alternate["data_records"], 2);
    assert_eq!(alternate["issues"], json!([]));
    let report = preview(&server, &headers, &bytes).await;
    assert_eq!(report["data_records"], 2);
    assert_eq!(report["issues"], json!([]));
    assert_eq!(counts(&pool).await, (0, 0));
    let grant = token(&report);
    let unconfirmed = format!(
        "{headers}X-Caskhead-Preview: {grant}\r\nX-Caskhead-Duplicates: reject\r\nX-Caskhead-Confirm: no\r\n"
    );
    server
        .request(COMMIT, &unconfirmed, "text/csv", &bytes, 422)
        .await;
    assert_eq!(counts(&pool).await, (0, 0));
    // The final record separator is optional. Both files are valid and contain
    // the same records, but only the reviewed bytes may authorize a write.
    commit(&server, &headers, altered, grant, "reject", 409).await;
    let mut extra_line = bytes.clone();
    extra_line.push(b'\n');
    commit(&server, &headers, &extra_line, grant, "reject", 409).await;
    assert_eq!(counts(&pool).await, (0, 0));
    let response = commit(&server, &headers, &bytes, grant, "reject", 200).await;
    assert_eq!(json_body(&response), json!({"inserted": 2, "skipped": 0}));
    assert_eq!(counts(&pool).await, (2, 2));
    commit(&server, &headers, &bytes, grant, "reject", 409).await;
    assert_eq!(counts(&pool).await, (2, 2));
}

#[tokio::test]
async fn explicit_repreview_after_discarded_commit_reply_finds_all_existing_without_writing() {
    let server = Server::start().await;
    let cookie = server.login().await;
    let page = server.send("GET /owner/import", &cookie, "", 200).await;
    let headers = format!(
        "{}{cookie}X-Caskhead-Csrf: {}\r\n",
        server.origin(),
        csrf_value(&page)
    );
    // Use file order different from bottle ID order, with a multiline record.
    let mut first = row(3, 30, "Synthetic A");
    first[19] = "=Synthetic, first line\nsecond line".into();
    let bytes = csv([first, row(1, 10, "Synthetic B"), row(2, 20, "Synthetic C")]);
    let initial = preview(&server, &headers, &bytes).await;
    assert_eq!(initial["data_records"], 3);
    assert_eq!(initial["issues"], json!([]));

    // The helper verifies HTTP 200; discard the success body instead of using
    // its counts. This models a lost confirmation, not a transport timeout.
    drop(commit(&server, &headers, &bytes, token(&initial), "reject", 200).await);
    let export_headers =
        format!("{headers}X-Caskhead-Filters: 0\r\nX-Caskhead-Csv: raw-confirmed\r\n");
    let readback = || server.send("GET /owner/export.csv", &export_headers, "", 200);
    let before = readback().await;
    let before = before.split_once("\r\n\r\n").unwrap().1;
    assert_eq!(before.as_bytes(), bytes.as_slice());
    let pool = caskhead::storage::open_current_read_only(server.dir.path())
        .await
        .unwrap();
    // The same observer detects commits even if row counts stay unchanged.
    let mut observer = pool.acquire().await.unwrap();
    let version_before: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();

    let repreview = preview(&server, &headers, &bytes).await;
    assert_eq!(repreview["data_records"], 3);
    assert_eq!(
        repreview["issues"],
        json!([
            {"record": 2, "kind": "existing_bottle"},
            {"record": 3, "kind": "existing_bottle"},
            {"record": 4, "kind": "existing_bottle"}
        ])
    );
    let version_after: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    assert_eq!(
        version_after, version_before,
        "re-preview wrote to the store"
    );
    let after = readback().await;
    assert_eq!(after.split_once("\r\n\r\n").unwrap().1, before);
}

#[tokio::test]
async fn completed_previews_supersede_older_grants_even_for_the_same_bytes() {
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner/import", &cookie, "", 200).await;
    let headers = format!(
        "{}{cookie}X-Caskhead-Csrf: {}\r\n",
        server.origin(),
        csrf_value(&page)
    );
    let bytes = csv([row(1, 10, "Synthetic")]);
    let first = preview(&server, &headers, &bytes).await;
    let second = preview(&server, &headers, &bytes).await;
    assert_ne!(token(&first), token(&second));
    commit(&server, &headers, &bytes, token(&first), "reject", 409).await;
    assert_eq!(counts(&pool).await, (0, 0));
    assert_eq!(
        json_body(&commit(&server, &headers, &bytes, token(&second), "reject", 200).await),
        json!({"inserted": 1, "skipped": 0})
    );
    assert_eq!(counts(&pool).await, (1, 1));
}

#[tokio::test]
async fn duplicates_are_rechecked_at_commit_and_reject_or_skip_atomically() {
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner/import", &cookie, "", 200).await;
    let headers = format!(
        "{}{cookie}X-Caskhead-Csrf: {}\r\n",
        server.origin(),
        csrf_value(&page)
    );
    let bytes = csv([row(1, 10, "Existing"), row(2, 20, "New")]);
    let before = preview(&server, &headers, &bytes).await;
    assert_eq!(before["issues"], json!([]));
    // Another writer creates the duplicate after review; commit must recheck.
    sqlx::raw_sql("INSERT INTO release(id,name) VALUES(x'0000000000000000000000000000000a','Existing'); INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status) VALUES(x'00000000000000000000000000000001',x'0000000000000000000000000000000a',750,750,'sealed');").execute(&pool).await.unwrap();
    commit(&server, &headers, &bytes, token(&before), "reject", 409).await;
    assert_eq!(counts(&pool).await, (1, 1));
    // A rejected commit consumed the grant, even if the policy changes.
    commit(&server, &headers, &bytes, token(&before), "skip", 409).await;
    let report = preview(&server, &headers, &bytes).await;
    assert_eq!(report["data_records"], 2);
    assert_eq!(
        report["issues"],
        json!([{"record":2,"kind":"existing_bottle"}])
    );
    assert_eq!(counts(&pool).await, (1, 1));
    assert_eq!(
        json_body(&commit(&server, &headers, &bytes, token(&report), "skip", 200).await),
        json!({"inserted":1,"skipped":1})
    );
    assert_eq!(counts(&pool).await, (2, 2));
    let names: Vec<String> = sqlx::query_scalar("SELECT name FROM release ORDER BY name")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(names, ["Existing", "New"]);
}

#[tokio::test]
async fn invalid_record_blocks_grant_and_does_not_expose_cells_or_write() {
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner/import", &cookie, "", 200).await;
    let headers = format!(
        "{}{cookie}X-Caskhead-Csrf: {}\r\n",
        server.origin(),
        csrf_value(&page)
    );
    assert_eq!(
        preview(&server, &headers, &csv([])).await,
        json!({"data_records": 0, "issues": [], "token": null})
    );
    let good = csv([row(1, 10, "Safe")]);
    let old = preview(&server, &headers, &good).await;
    let mut invalid = row(2, 20, "private-synthetic-cell");
    invalid[11] = "not-a-volume".into();
    let bytes = csv([row(1, 10, "Safe"), invalid]);
    let report = preview(&server, &headers, &bytes).await;
    assert_eq!(report["data_records"], 2);
    assert_eq!(
        report["issues"],
        json!([{"record":3,"kind":"invalid_field","field":"capacity_ml"}])
    );
    assert!(report["token"].is_null());
    assert!(!report.to_string().contains("private-synthetic-cell"));
    assert!(!report.to_string().contains("not-a-volume"));
    commit(&server, &headers, &good, token(&old), "reject", 409).await;
    assert_eq!(counts(&pool).await, (0, 0));
}
