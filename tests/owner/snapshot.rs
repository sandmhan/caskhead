//! Compare owner exports on each side of the same SQLite commit (F14, F16).
use super::{
    Server, csrf_value, inventory_drill::stop, recovery_compare::owner_zip, snapshot_csv,
    snapshot_photos, snapshot_writer,
};
use caskhead::storage;
use std::fs;

async fn download(server: &Server, cookie: &str, committed: bool) -> (String, Vec<u8>) {
    let csv = snapshot_csv::north(server, cookie, committed).await;
    let page = server.send("GET /owner/collection", cookie, "", 200).await;
    let headers = format!("{}{cookie}", server.origin());
    let zip = owner_zip(server, &headers, csrf_value(&page)).await;
    (csv, zip)
}

#[tokio::test]
async fn owner_downloads_observe_only_committed_photo_and_location_changes() {
    super::legacy_ui!(owner_downloads_observe_only_committed_photo_and_location_changes);
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;

    // The new PNG already exists on disk while only the writer sees its row.
    // Keep the transaction open across both requests; no sleeps or racing tasks.
    let (writer, old, new) = snapshot_writer::hold(&pool, server.dir.path()).await;
    snapshot_csv::apply_north(&server, &cookie).await;
    let before = download(&server, &cookie, false).await;
    writer.commit().await.unwrap();
    let after = download(&server, &cookie, true).await;
    assert_ne!(before.0, after.0);

    let source = stop(server, pool).await;
    let original = source.path().to_owned();
    source.close().unwrap();
    assert!(!original.try_exists().unwrap());

    for ((csv, zip), replacement) in [(before, None), (after, Some(new.as_slice()))] {
        let scratch = tempfile::tempdir().unwrap();
        let archive = scratch.path().join("owner.zip");
        fs::write(&archive, zip).unwrap();
        let restored = storage::restore_scratch(&archive, scratch.path())
            .await
            .unwrap();
        fs::remove_file(archive).unwrap();
        let pool = storage::open(restored.path()).await.unwrap();
        snapshot_photos::check(&pool, restored.path(), &old, replacement).await;
        let server = Server::with_pool(restored, pool.clone()).await;
        let cookie = server.login().await;
        snapshot_csv::apply_north(&server, &cookie).await;
        let exported = snapshot_csv::north(&server, &cookie, replacement.is_some()).await;
        assert_eq!(exported, csv, "scratch CSV differs from the live download");
        stop(server, pool).await.close().unwrap();
    }
}
