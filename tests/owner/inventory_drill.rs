//! Phase 01: use owner requests, not seed SQL, from first entry to recovered download.
use super::{
    Server, csrf_value, drill_edits, drill_purchases, lifecycle_history, recovery_compare,
};
use caskhead::storage;
use std::fs;

async fn gift_csv(server: &Server, cookie: &str, second: &str) -> String {
    let page = server.send("GET /owner/collection", cookie, "", 200).await;
    assert_eq!(page.matches("data-bottle=\"").count(), 2);
    let csrf = csrf_value(&page);
    let filter = serde_json::json!({"csrf":csrf,"search":"","kind":"","location":"Shelf A",
        "tag":"gift","status":"sealed","sort":"name","archived":false});
    server
        .filters(
            &format!("{}{cookie}", server.origin()),
            &filter.to_string(),
            303,
        )
        .await;
    let selected = server.send("GET /owner/collection", cookie, "", 200).await;
    assert_eq!(selected.matches("data-bottle=\"").count(), 1);
    assert!(selected.contains(&format!(r#"data-bottle="{second}" data-revision="3""#)));
    let (_, version) = selected.split_once(r#"data-filter-version=""#).unwrap();
    let version = version.split_once('"').unwrap().0;
    let response = server
        .send(
            "GET /owner/export.csv",
            &format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: {version}\r\n"),
            "",
            200,
        )
        .await;
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(
        head.lines()
            .any(|line| line == "content-type: text/csv; charset=utf-8")
    );
    assert!(
        head.lines()
            .any(|line| line == r#"content-disposition: attachment; filename="caskhead.csv""#)
    );
    let mut reader = csv::Reader::from_reader(body.as_bytes());
    let mut rows = reader.records();
    let row = rows.next().unwrap().unwrap();
    assert_eq!(row[0].replace('-', ""), second);
    assert_eq!(
        (&row[13], &row[15], &row[16], &row[17], &row[18]),
        ("sealed", "5100", "USD", "Shelf A", r#"["gift"]"#)
    );
    assert!(rows.next().is_none());
    body.to_owned()
}

pub(super) async fn stop(mut server: Server, pool: sqlx::SqlitePool) -> tempfile::TempDir {
    server.task.abort();
    assert!((&mut server.task).await.unwrap_err().is_cancelled());
    let dir = std::mem::replace(&mut server.dir, tempfile::tempdir().unwrap());
    drop(server);
    pool.close().await;
    dir
}

#[tokio::test]
async fn entered_purchases_survive_restart_and_independent_recovery() {
    super::legacy_ui!(entered_purchases_survive_restart_and_independent_recovery);
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let (first, second) = drill_purchases::enter(&server, &cookie).await;
    let png = drill_edits::edit(&server, &cookie, &second).await;
    let before = gift_csv(&server, &cookie, &second).await;

    let dir = stop(server, pool).await;
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    assert_eq!(gift_csv(&server, &cookie, &second).await, before);
    let scratch = tempfile::tempdir().unwrap();
    let restored = recover(server, pool, &cookie, scratch.path()).await;
    let pool = storage::open(restored.path()).await.unwrap();
    lifecycle_history::check(&pool, &first, &second, &png, 3).await;
    let server = Server::with_pool(restored, pool.clone()).await;
    let cookie = server.login().await;
    assert_eq!(gift_csv(&server, &cookie, &second).await, before);
    stop(server, pool).await.close().unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn filtered_owner_zip_recovers_a_writable_collection_through_the_cli() {
    super::legacy_ui!(filtered_owner_zip_recovers_a_writable_collection_through_the_cli);
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let (first, second) = drill_purchases::enter(&server, &cookie).await;
    let png = drill_edits::edit(&server, &cookie, &second).await;
    let before = gift_csv(&server, &cookie, &second).await;
    let zip = download_and_remove_source(server, pool, &cookie).await;

    let (_private, recovered) = tokio::task::spawn_blocking(move || super::zip_cli::recover(&zip))
        .await
        .unwrap();
    let pool = storage::open(recovered.path()).await.unwrap();
    lifecycle_history::check(&pool, &first, &second, &png, 3).await;
    let server = Server::with_pool(recovered, pool.clone()).await;
    server.send("GET /owner/collection", &cookie, "", 401).await;
    let cookie = server.login().await;
    assert_eq!(gift_csv(&server, &cookie, &second).await, before);
    super::zip_reopen::edit(&server, &cookie, &first, &second, &png).await;

    let recovered = stop(server, pool).await;
    let pool = storage::open(recovered.path()).await.unwrap();
    let server = Server::with_pool(recovered, pool.clone()).await;
    server.send("GET /owner/collection", &cookie, "", 401).await;
    let cookie = server.login().await;
    super::zip_reopen::check(&server, &cookie, &first, &second, &png).await;
    stop(server, pool).await.close().unwrap();
}

/// A filtered view must still produce an unfiltered, self-contained backup.
async fn download_and_remove_source(
    server: Server,
    pool: sqlx::SqlitePool,
    cookie: &str,
) -> Vec<u8> {
    let page = server.send("GET /owner/collection", cookie, "", 200).await;
    let headers = format!("{}{cookie}", server.origin());
    let zip = recovery_compare::owner_zip(&server, &headers, csrf_value(&page)).await;
    let source = stop(server, pool).await;
    let source_path = source.path().to_owned();
    source.close().unwrap();
    assert!(
        !source_path.try_exists().unwrap(),
        "restore must not use the source"
    );
    zip
}

pub(super) async fn recover(
    server: Server,
    pool: sqlx::SqlitePool,
    cookie: &str,
    scratch: &std::path::Path,
) -> tempfile::TempDir {
    let zip = download_and_remove_source(server, pool, cookie).await;
    let archive = scratch.join("owner.zip");
    fs::write(&archive, zip).unwrap();
    let restored = storage::restore_scratch(&archive, scratch).await.unwrap();
    fs::remove_file(archive).unwrap();
    restored
}
