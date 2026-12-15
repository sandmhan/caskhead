use std::{fs, os::unix::fs::PermissionsExt};

use caskhead::storage;

#[tokio::test]
async fn recovery_is_private_and_independent_of_a_live_writer() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("live");
    let archive = root.path().join("collection.zip");
    let restored = root.path().join("recovered collection");
    let pool = storage::open(&live).await.unwrap();
    sqlx::query("INSERT INTO distillery(id,name) VALUES(zeroblob(16),'Committed')")
        .execute(&pool)
        .await
        .unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("INSERT INTO distillery(id,name) VALUES(randomblob(16),'Pending')")
        .execute(&mut *writer)
        .await
        .unwrap();
    storage::backup_zip(&pool, &archive).await.unwrap();
    storage::restore_new(&archive, &restored).await.unwrap();
    writer.commit().await.unwrap();
    pool.close().await;

    for path in [
        restored.clone(),
        restored.join("caskhead.sqlite3"),
        restored.join("photos"),
    ] {
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
    }
    for (dir, expected) in [
        (restored, vec!["Committed"]),
        (live, vec!["Committed", "Pending"]),
    ] {
        let db = storage::open_current_read_only(&dir).await.unwrap();
        let names: Vec<String> = sqlx::query_scalar("SELECT name FROM distillery ORDER BY name")
            .fetch_all(&db)
            .await
            .unwrap();
        assert_eq!(names, expected);
        db.close().await;
    }
}
