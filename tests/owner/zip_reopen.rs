//! F16, F03 (#8): edit a recovered purchase and verify it after reopening.
use super::{
    Server, assert_current_png, csrf_value, drill_edits, drill_purchases,
    inventory_drill::{download_then_remove_source, gift_csv, stop},
    lifecycle_history, zip_cli,
};
use caskhead::{storage, web::owner_router};
use serde_json::{Value, json};
use std::{fs::Permissions, os::unix::fs::PermissionsExt};

#[tokio::test]
async fn downloaded_owner_zip_survives_cli_recovery_and_restart() {
    let source = tempfile::tempdir().unwrap();
    let pool = storage::open(source.path()).await.unwrap();
    let server = Server::with_pool(source, pool.clone()).await;
    let cookie = server.login().await;
    let (first, second) = drill_purchases::enter(&server, &cookie).await;
    let png = drill_edits::edit(&server, &cookie, &second).await;
    let csv = gift_csv(&server, &cookie, &second).await;
    let zip = download_then_remove_source(server, pool, &cookie).await;

    let (root, destination) = tokio::task::spawn_blocking(move || {
        let root = tempfile::Builder::new()
            .permissions(Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let destination = zip_cli::recover(root.path(), &zip);
        (root, destination)
    })
    .await
    .unwrap();

    // Both the source and archives are gone; open the exact directory the CLI published.
    let pool = storage::open(&destination).await.unwrap();
    lifecycle_history::check(&pool, &first, &second, &png, 3).await;
    let server = Server::with_router_at(root, &destination, pool.clone(), owner_router).await;
    server.send("GET /owner/collection", &cookie, "", 401).await;
    let cookie = server.login().await;
    assert_eq!(gift_csv(&server, &cookie, &second).await, csv);
    edit(&server, &cookie, &first, &second, &png).await;

    let root = stop(server, pool).await;
    let pool = storage::open(&destination).await.unwrap();
    let server = Server::with_router_at(root, &destination, pool.clone(), owner_router).await;
    server.send("GET /owner/collection", &cookie, "", 401).await;
    let cookie = server.login().await;
    check(&server, &cookie, &first, &second, &png).await;
    stop(server, pool).await.close().unwrap();
}

/// On the recovered drill fixture, change only the second purchase's tag.
async fn edit(server: &Server, cookie: &str, first: &str, second: &str, png: &[u8]) {
    let page = server.send("GET /owner", cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let loaded = assert_state(server, cookie, csrf, [first, second], png, 3, "gift").await;

    // The owner API replaces both arrays, so pass back the loaded fields unchanged.
    let body = json!({"csrf": csrf, "confirm": true, "bottle": second,
        "revision": "3", "tags": ["recovered"], "fields": loaded["fields"]});
    let saved = server
        .request(
            "POST /owner/metadata",
            &format!("{}{cookie}", server.origin()),
            "application/json",
            body.to_string(),
            303,
        )
        .await;
    assert!(saved.contains("location: /owner/collection\r\n"));
}

/// With a fresh owner session after restart, verify the edit without writing.
async fn check(server: &Server, cookie: &str, first: &str, second: &str, png: &[u8]) {
    let page = server.send("GET /owner", cookie, "", 200).await;
    let csrf = csrf_value(&page);
    assert_state(server, cookie, csrf, [first, second], png, 4, "recovered").await;
}

async fn assert_state(
    server: &Server,
    cookie: &str,
    csrf: &str,
    [first, second]: [&str; 2],
    png: &[u8],
    revision: i64,
    tag: &str,
) -> Value {
    assert_ne!(first, second);
    let target = |id| format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {id}\r\n");
    let edited = target(second);
    assert_current_png(server, &edited, csrf, revision, png).await;
    let loaded = metadata(server, &edited, revision).await;
    assert_eq!(
        loaded,
        json!({"tags": [tag], "fields": [["Mark", "text", "001"]]})
    );

    let sibling = target(first);
    let empty = server.send("GET /owner/photo", &sibling, "", 204).await;
    assert!(empty.contains("x-caskhead-revision: 1\r\n"));
    assert_eq!(
        metadata(server, &sibling, 1).await,
        json!({"tags": [], "fields": []})
    );
    loaded
}

async fn metadata(server: &Server, target: &str, revision: i64) -> Value {
    let reply = server
        .send(
            "GET /owner/metadata",
            &format!("{target}X-Caskhead-Revision: {revision}\r\n"),
            "",
            200,
        )
        .await;
    serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap()
}
