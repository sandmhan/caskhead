//! An archive hides the purchase; it must not truncate its history or photo in a backup.
use super::{
    Server, csrf_value, drill_edits, drill_purchases,
    inventory_drill::{recover, stop},
    lifecycle_contents,
    lifecycle_filters::finished_csv,
    lifecycle_history,
};
use caskhead::storage;

async fn change_archive(server: &Server, cookie: &str, id: &str, revision: &str, action: &str) {
    let page = server.send("GET /owner/collection", cookie, "", 200).await;
    assert!(page.contains(&format!(
        r#"data-archive="{id}" data-revision="{revision}" data-action="{action}""#
    )));
    let headers = format!("{}{cookie}", server.origin());
    let body = serde_json::json!({
        "csrf": csrf_value(&page), "confirm": true, "bottle": id,
        "revision": revision, "action": action,
    })
    .to_string();
    const POST: &str = "POST /owner/archive";
    const JSON: &str = "application/json";
    let saved = server.request(POST, &headers, JSON, &body, 303).await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    // Replaying the same confirmation must not add a revision.
    server.request(POST, &headers, JSON, &body, 409).await;
}

#[tokio::test]
async fn archived_finished_purchase_can_be_reactivated_after_independent_recovery() {
    super::legacy_ui!(archived_finished_purchase_can_be_reactivated_after_independent_recovery);
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let (first, second) = drill_purchases::enter(&server, &cookie).await;
    let png = drill_edits::edit(&server, &cookie, &second).await;
    lifecycle_contents::finish(&server, &cookie, &second).await;
    change_archive(&server, &cookie, &second, "5", "archive").await;
    let before = finished_csv(&server, &cookie, &second, true).await;

    let dir = stop(server, pool).await;
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    assert_eq!(finished_csv(&server, &cookie, &second, true).await, before);

    let scratch = tempfile::tempdir().unwrap();
    let restored = recover(server, pool, &cookie, scratch.path()).await;
    let pool = storage::open(restored.path()).await.unwrap();
    lifecycle_history::check(&pool, &first, &second, &png, 6).await;
    let server = Server::with_pool(restored, pool.clone()).await;
    let cookie = server.login().await;
    assert_eq!(finished_csv(&server, &cookie, &second, true).await, before);

    change_archive(&server, &cookie, &second, "6", "restore").await;
    lifecycle_history::check(&pool, &first, &second, &png, 7).await;
    // Archive state affects membership, not the CSV columns.
    assert_eq!(finished_csv(&server, &cookie, &second, false).await, before);
    stop(server, pool).await.close().unwrap();
}
