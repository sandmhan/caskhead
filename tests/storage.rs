use std::path::Path;

use caskhead::storage;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

async fn connect(path: &Path) -> SqliteConnection {
    SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true),
    )
    .await
    .unwrap()
}

async fn version(db: &mut SqliteConnection) -> i64 {
    sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(db)
        .await
        .unwrap()
}

async fn old_database(dir: &Path) -> SqliteConnection {
    let mut db = connect(&dir.join("caskhead.sqlite3")).await;
    sqlx::raw_sql(include_str!("../fixtures/storage-v1.sql"))
        .execute(&mut db)
        .await
        .unwrap();
    db
}

async fn check_original(db: &mut SqliteConnection) {
    assert_eq!(version(db).await, 1);
    let original: (String, i64) = sqlx::query_as("SELECT name, revision FROM distillery")
        .fetch_one(&mut *db)
        .await
        .unwrap();
    assert_eq!(original, ("Fixture".into(), 7));
    assert!(
        sqlx::query("SELECT country FROM distillery")
            .execute(db)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn pool_enforces_foreign_keys_and_survives_restart() {
    let root = tempdir().unwrap();
    let dir = root.path().join("nested/cellar ?#'");
    let pool = storage::open(&dir).await.unwrap();
    assert!(dir.join("caskhead.sqlite3").is_file());
    let mut held = Vec::new();
    for _ in 0..4 {
        let mut db = pool.acquire().await.unwrap();
        assert_eq!(version(&mut db).await, 10);
        let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(&mut *db)
            .await
            .unwrap();
        assert_eq!(mode, "wal");
        let timeout: i64 = sqlx::query_scalar("PRAGMA busy_timeout")
            .fetch_one(&mut *db)
            .await
            .unwrap();
        assert_eq!(timeout, 5000);
        held.push(db);
    }
    sqlx::query("CREATE TABLE child (parent BLOB REFERENCES distillery(id))")
        .execute(&mut *held[0])
        .await
        .unwrap();
    for db in &mut held {
        let err = sqlx::query("INSERT INTO child VALUES (zeroblob(16))")
            .execute(&mut **db)
            .await
            .unwrap_err();
        assert!(err.as_database_error().unwrap().is_foreign_key_violation());
    }
    // Remove the synthetic FK probe; startup rejects extra schema objects.
    sqlx::query("DROP TABLE child")
        .execute(&mut *held[0])
        .await
        .unwrap();
    drop(held);
    sqlx::query("INSERT INTO distillery(id, name) VALUES (randomblob(16), ?)")
        .bind("Synthetic")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    let reopened = storage::open(&dir).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT name FROM distillery")
        .fetch_one(&reopened)
        .await
        .unwrap();
    assert_eq!(name, "Synthetic");
    assert!(!std::fs::read_dir(dir).unwrap().any(|p| {
        p.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("pre-upgrade-")
    }));
    reopened.close().await;
}

#[tokio::test]
async fn upgrade_preserves_wal_data_and_recoverable_snapshot() {
    let dir = tempdir().unwrap();
    // Leave the original connection open with a committed change in the WAL.
    let mut old = old_database(dir.path()).await;
    sqlx::raw_sql("PRAGMA journal_mode=WAL; UPDATE distillery SET revision=7")
        .execute(&mut old)
        .await
        .unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let row: (String, i64, Option<String>) =
        sqlx::query_as("SELECT name, revision, region FROM distillery")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(row, ("Fixture".into(), 7, None));
    assert_eq!(version(&mut old).await, 10);
    pool.close().await;
    old.close().await.unwrap();
    let snapshots: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    assert_eq!(snapshots.len(), 1);
    let recovery = tempdir().unwrap();
    std::fs::copy(
        snapshots[0].join("snapshot.sqlite3"),
        recovery.path().join("caskhead.sqlite3"),
    )
    .unwrap();
    let mut restored = connect(&recovery.path().join("caskhead.sqlite3")).await;
    check_original(&mut restored).await;
}

#[tokio::test]
async fn inventory_upgrade_preserves_origin_and_v2_rollback_point() {
    let dir = tempdir().unwrap();
    let mut old = old_database(dir.path()).await;
    sqlx::raw_sql(include_str!("../fixtures/storage-v2-upgrade.sql"))
        .execute(&mut old)
        .await
        .unwrap();
    assert_eq!(version(&mut old).await, 2);
    old.close().await.unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let region: String = sqlx::query_scalar("SELECT region FROM distillery WHERE revision=7")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(region, "Synthetic");
    sqlx::query("INSERT INTO release(id,distillery_id,name) SELECT zeroblob(16),id,'Sample' FROM distillery")
        .execute(&pool).await.unwrap();
    pool.close().await;

    let snapshot = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|p| p.unwrap().path())
        .find(|p| p.is_dir())
        .unwrap()
        .join("snapshot.sqlite3");
    let recovery = tempdir().unwrap();
    let path = recovery.path().join("caskhead.sqlite3");
    std::fs::copy(snapshot, &path).unwrap();
    let mut restored = connect(&path).await;
    assert_eq!(version(&mut restored).await, 2);
    let row: (String, String, i64) =
        sqlx::query_as("SELECT name, region, revision FROM distillery")
            .fetch_one(&mut restored)
            .await
            .unwrap();
    assert_eq!(row, ("Fixture".into(), "Synthetic".into(), 7));
    let releases: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sqlite_schema WHERE name='release'")
            .fetch_one(&mut restored)
            .await
            .unwrap();
    assert_eq!(releases, 0);
    restored.close().await.unwrap();
    storage::open(recovery.path()).await.unwrap().close().await;
}

#[tokio::test]
async fn metadata_upgrade_preserves_inventory_and_v3_rollback_point() {
    let dir = tempdir().unwrap();
    let mut old = old_database(dir.path()).await;
    for script in [include_str!("../fixtures/storage-v2-upgrade.sql"), include_str!("../migrations/003_inventory.sql"),
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Example');
         INSERT INTO bottle (id,release_id,capacity_ml,remaining_ml,status) VALUES (zeroblob(16),zeroblob(16),750,750,'sealed');
         UPDATE bottle SET revision=2, remaining_ml=500, status='opened';"] {
        sqlx::raw_sql(script).execute(&mut old).await.unwrap();
    }
    assert_eq!(version(&mut old).await, 3);
    old.close().await.unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let inventory = "SELECT b.remaining_ml,h.remaining_ml FROM bottle b JOIN bottle_history h ON b.id=h.bottle_id WHERE b.revision=2 AND h.revision=1";
    assert_eq!(
        sqlx::query_as::<_, (i64, i64)>(inventory)
            .fetch_one(&pool)
            .await
            .unwrap(),
        (500, 750)
    );
    sqlx::query("INSERT INTO bottle_metadata (bottle_id,revision) VALUES (zeroblob(16),2)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    let snapshot = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|p| p.unwrap().path())
        .find(|p| p.is_dir())
        .unwrap()
        .join("snapshot.sqlite3");
    let recovery = tempdir().unwrap();
    let path = recovery.path().join("caskhead.sqlite3");
    std::fs::copy(snapshot, &path).unwrap();
    let mut restored = connect(&path).await;
    assert_eq!(version(&mut restored).await, 3);
    assert_eq!(
        sqlx::query_as::<_, (i64, i64)>(inventory)
            .fetch_one(&mut restored)
            .await
            .unwrap(),
        (500, 750)
    );
    let tables: i64 = sqlx::query_scalar("SELECT count(*) FROM sqlite_schema WHERE name IN ('bottle_metadata','bottle_tag','bottle_field')").fetch_one(&mut restored).await.unwrap();
    assert_eq!(tables, 0);
    restored.close().await.unwrap();
    storage::open(recovery.path()).await.unwrap().close().await;
}

#[tokio::test]
async fn photo_upgrade_preserves_tags_and_v4_rollback_point() {
    let dir = tempdir().unwrap();
    let mut old = old_database(dir.path()).await;
    for script in [
        include_str!("../fixtures/storage-v2-upgrade.sql"),
        include_str!("../migrations/003_inventory.sql"),
        include_str!("../migrations/004_metadata.sql"),
        "INSERT INTO release (id,name) VALUES (zeroblob(16),'Example');
         INSERT INTO bottle (id,release_id,capacity_ml,remaining_ml,status)
             VALUES (zeroblob(16),zeroblob(16),750,750,'sealed');
         UPDATE bottle SET revision=2;
         INSERT INTO bottle_metadata VALUES (zeroblob(16),2);
         INSERT INTO bottle_tag VALUES (zeroblob(16),2,'gift');",
    ] {
        sqlx::raw_sql(script).execute(&mut old).await.unwrap();
    }
    assert_eq!(version(&mut old).await, 4);
    old.close().await.unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let tag = "SELECT tag FROM bottle_tag JOIN bottle_history USING (bottle_id)
               WHERE bottle_tag.revision=2 AND bottle_history.revision=1";
    assert_eq!(
        sqlx::query_scalar::<_, String>(tag)
            .fetch_one(&pool)
            .await
            .unwrap(),
        "gift"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM photo")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    pool.close().await;

    let snapshot = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|p| p.unwrap().path())
        .find(|p| p.join("snapshot.sqlite3").is_file())
        .unwrap();
    let recovery = tempdir().unwrap();
    let path = recovery.path().join("caskhead.sqlite3");
    std::fs::copy(snapshot.join("snapshot.sqlite3"), &path).unwrap();
    let mut restored = connect(&path).await;
    assert_eq!(version(&mut restored).await, 4);
    assert_eq!(
        sqlx::query_scalar::<_, String>(tag)
            .fetch_one(&mut restored)
            .await
            .unwrap(),
        "gift"
    );
    let tables: i64 = sqlx::query_scalar("SELECT count(*) FROM sqlite_schema WHERE name='photo'")
        .fetch_one(&mut restored)
        .await
        .unwrap();
    assert_eq!(tables, 0);
    restored.close().await.unwrap();
    storage::open(recovery.path()).await.unwrap().close().await;
}

#[tokio::test]
async fn barcode_upgrade_preserves_inventory_and_v5_rollback_point() {
    let dir = tempdir().unwrap();
    let mut old = old_database(dir.path()).await;
    for script in [
        include_str!("../fixtures/storage-v2-upgrade.sql"),
        include_str!("../migrations/003_inventory.sql"),
        include_str!("../migrations/004_metadata.sql"),
        include_str!("../migrations/005_photo.sql"),
        "INSERT INTO release (id,name) VALUES (zeroblob(16),'Example');
         INSERT INTO bottle (id,release_id,capacity_ml,remaining_ml,status)
             VALUES (zeroblob(16),zeroblob(16),750,750,'sealed');
         UPDATE bottle SET revision=2, remaining_ml=500, status='opened';",
    ] {
        sqlx::raw_sql(script).execute(&mut old).await.unwrap();
    }
    assert_eq!(version(&mut old).await, 5);
    old.close().await.unwrap();

    let inventory = "SELECT r.name, b.remaining_ml, h.remaining_ml
                     FROM release r JOIN bottle b ON b.release_id=r.id
                     JOIN bottle_history h ON h.bottle_id=b.id
                     WHERE b.revision=2 AND h.revision=1";
    let expected = (String::from("Example"), 500, 750);
    let count = "SELECT count(*) FROM barcode";
    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(
        sqlx::query_as::<_, (String, i64, i64)>(inventory)
            .fetch_one(&pool)
            .await
            .unwrap(),
        expected
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(count)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    pool.close().await;

    let snapshot = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|p| p.unwrap().path().join("snapshot.sqlite3"))
        .find(|path| path.is_file())
        .unwrap();
    let recovery = tempdir().unwrap();
    let path = recovery.path().join("caskhead.sqlite3");
    std::fs::copy(snapshot, &path).unwrap();
    let mut restored = connect(&path).await;
    assert_eq!(version(&mut restored).await, 5);
    assert_eq!(
        sqlx::query_as::<_, (String, i64, i64)>(inventory)
            .fetch_one(&mut restored)
            .await
            .unwrap(),
        expected
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM sqlite_schema WHERE name='barcode'")
            .fetch_one(&mut restored)
            .await
            .unwrap(),
        0
    );
    restored.close().await.unwrap();
    storage::open(recovery.path()).await.unwrap().close().await;
}

#[tokio::test]
async fn rejects_partially_applied_migration_before_snapshot() {
    let dir = tempdir().unwrap();
    let mut db = old_database(dir.path()).await;
    // An extra column is schema drift even when the original constraints match.
    sqlx::raw_sql(
        "UPDATE distillery SET revision=7; ALTER TABLE distillery ADD COLUMN region TEXT",
    )
    .execute(&mut db)
    .await
    .unwrap();
    assert!(matches!(
        storage::open(dir.path()).await,
        Err(storage::Error::Invalid)
    ));
    assert!(
        !std::fs::read_dir(dir.path())
            .unwrap()
            .any(|p| p.unwrap().path().is_dir())
    );
    check_original(&mut db).await;
}

#[tokio::test]
async fn serve_migrates_before_listening_and_refuses_downgrade() {
    use std::{process::Stdio, time::Duration};
    use tokio::{
        io::{AsyncBufReadExt, BufReader},
        process::Command,
        time::timeout,
    };

    let dir = tempdir().unwrap();
    old_database(dir.path()).await.close().await.unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    command
        .args(["serve", "--port", "0"])
        .env("CASKHEAD_DATA_DIR", dir.path())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let limit = Duration::from_secs(10);
    for _ in 0..2 {
        let mut child = command.spawn().unwrap();
        let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
        let message = timeout(limit, lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(
            message.starts_with("Listening on http://127.0.0.1:"),
            "{message}"
        );
        let mut db = connect(&dir.path().join("caskhead.sqlite3")).await;
        assert_eq!(version(&mut db).await, 10);
        let name: String = sqlx::query_scalar("SELECT name FROM distillery")
            .fetch_one(&mut db)
            .await
            .unwrap();
        assert_eq!(name, "Fixture");
        db.close().await.unwrap();
        child.kill().await.unwrap();
    }
    let mut db = connect(&dir.path().join("caskhead.sqlite3")).await;
    sqlx::query("PRAGMA user_version=99")
        .execute(&mut db)
        .await
        .unwrap();
    db.close().await.unwrap();
    let output = timeout(limit, command.output()).await.unwrap().unwrap();
    let error = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(error.contains("newer"));
    assert!(!error.contains("Listening") && !error.contains(dir.path().to_str().unwrap()));
}

#[tokio::test]
async fn rejects_existing_foreign_key_violations() {
    let dir = tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    pool.close().await;
    let mut db = connect(&dir.path().join("caskhead.sqlite3")).await;
    sqlx::raw_sql(
        "PRAGMA foreign_keys=OFF;
                   CREATE TABLE child (parent BLOB REFERENCES distillery(id));
                   INSERT INTO child VALUES (zeroblob(16));",
    )
    .execute(&mut db)
    .await
    .unwrap();
    db.close().await.unwrap();
    assert!(matches!(
        storage::open(dir.path()).await,
        Err(storage::Error::ForeignKey)
    ));
}

#[cfg(unix)]
#[tokio::test]
async fn private_files_and_no_database_symlinks() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let root = tempdir().unwrap();
    let dir = root.path().join("cellar");
    storage::open(&dir).await.unwrap().close().await;
    let db = dir.join("caskhead.sqlite3");
    for path in [&dir, &db] {
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
    symlink(db, root.path().join("caskhead.sqlite3")).unwrap();
    assert!(matches!(
        storage::open(root.path()).await,
        Err(storage::Error::Invalid)
    ));
}

async fn reject_incompatible(sql: &'static str) {
    let dir = tempdir().unwrap();
    let file = dir.path().join("caskhead.sqlite3");
    let mut db = connect(&file).await;
    sqlx::raw_sql("PRAGMA application_id=0x4341534b;
                   CREATE TABLE distillery(id TEXT, name TEXT, created_at TEXT, updated_at TEXT, revision INTEGER);
                   INSERT INTO distillery(name) VALUES ('Fixture');")
        .execute(&mut db).await.unwrap();
    sqlx::raw_sql(sql).execute(&mut db).await.unwrap();
    db.close().await.unwrap();
    let before = std::fs::read(&file).unwrap();
    assert!(matches!(
        storage::open(dir.path()).await,
        Err(storage::Error::Invalid)
    ));
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn rejects_incompatible_v1_before_upgrade() {
    reject_incompatible("PRAGMA user_version=1").await;
}

#[tokio::test]
async fn rejects_incompatible_v2_before_serving() {
    reject_incompatible(include_str!("../migrations/002_origin.sql")).await;
}

// Capture an interrupted upgrade at a real cache spill. The only writer is
// paused with an uncommitted transaction; no clean shutdown in the fixture.
async fn interrupted_upgrade(newer: bool) -> tempfile::TempDir {
    let source = tempdir().unwrap();
    let mut db = old_database(source.path()).await;
    if newer {
        sqlx::query("PRAGMA user_version=99")
            .execute(&mut db)
            .await
            .unwrap();
    }
    sqlx::raw_sql(
        "PRAGMA journal_mode=DELETE; PRAGMA cache_size=3; PRAGMA cache_spill=ON;
                   BEGIN IMMEDIATE; UPDATE distillery SET revision=999;",
    )
    .execute(&mut db)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!("../migrations/002_origin.sql"))
        .execute(&mut db)
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TABLE spill(data BLOB); INSERT INTO spill VALUES(zeroblob(262144));")
        .execute(&mut db)
        .await
        .unwrap();
    let crash = tempdir().unwrap();
    for name in ["caskhead.sqlite3", "caskhead.sqlite3-journal"] {
        std::fs::copy(source.path().join(name), crash.path().join(name)).unwrap();
    }
    db.close().await.unwrap();
    crash
}

#[tokio::test]
async fn recovers_interrupted_upgrade_before_migrating() {
    let dir = interrupted_upgrade(false).await;
    let pool = storage::open(dir.path()).await.unwrap();
    let row: (String, i64, Option<String>) =
        sqlx::query_as("SELECT name, revision, region FROM distillery")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(row, ("Fixture".into(), 6, None));
    assert!(!dir.path().join("caskhead.sqlite3-journal").exists());
    pool.close().await;
}

#[tokio::test]
async fn leaves_newer_hot_journal_untouched() {
    let dir = interrupted_upgrade(true).await;
    let db = dir.path().join("caskhead.sqlite3");
    let journal = dir.path().join("caskhead.sqlite3-journal");
    let before = std::fs::read(&db).unwrap();
    let undo = std::fs::read(&journal).unwrap();
    assert!(matches!(
        storage::open(dir.path()).await,
        Err(storage::Error::Newer(99))
    ));
    assert!(std::fs::read(db).unwrap() == before);
    assert!(std::fs::read(journal).unwrap() == undo);
}

#[tokio::test]
async fn rejects_newer_schema_without_checkpointing_wal() {
    let source = tempdir().unwrap();
    let pool = storage::open(source.path()).await.unwrap();
    let mut writer = pool.acquire().await.unwrap();
    sqlx::raw_sql("PRAGMA wal_autocheckpoint=0; PRAGMA user_version=99")
        .execute(&mut *writer)
        .await
        .unwrap();
    // Freeze both files while the only writer is idle. Model a crash with no
    // last-connection checkpoint; the disposable WAL index can be rebuilt.
    let dir = tempdir().unwrap();
    let file = dir.path().join("caskhead.sqlite3");
    let wal = dir.path().join("caskhead.sqlite3-wal");
    let main_bytes = std::fs::read(source.path().join("caskhead.sqlite3")).unwrap();
    let wal_bytes = std::fs::read(source.path().join("caskhead.sqlite3-wal")).unwrap();
    assert_eq!(&main_bytes[60..64], &10_i32.to_be_bytes());
    assert!(!wal_bytes.is_empty());
    std::fs::write(&file, &main_bytes).unwrap();
    std::fs::write(&wal, &wal_bytes).unwrap();
    drop(writer);
    pool.close().await;
    assert!(matches!(
        storage::open(dir.path()).await,
        Err(storage::Error::Newer(99))
    ));
    assert!(
        std::fs::read(&file).unwrap() == main_bytes,
        "unexpected checkpoint"
    );
    assert!(std::fs::read(&wal).unwrap() == wal_bytes, "WAL changed");
}

#[tokio::test]
async fn refuses_orphaned_sidecars_without_touching_files() {
    for suffix in ["-wal", "-journal", "-shm"] {
        for empty_file in [false, true] {
            let dir = tempdir().unwrap();
            let db = dir.path().join("caskhead.sqlite3");
            if empty_file {
                std::fs::File::create(&db).unwrap();
            }
            let sidecar = dir.path().join(format!("caskhead.sqlite3{suffix}"));
            let original = b"synthetic recovery data";
            std::fs::write(&sidecar, original).unwrap();
            assert!(
                matches!(
                    storage::open(dir.path()).await,
                    Err(storage::Error::Invalid)
                ),
                "{suffix} empty={empty_file}"
            );
            assert_eq!(std::fs::read(sidecar).unwrap(), original);
            assert_eq!(db.exists(), empty_file);
            if empty_file {
                assert_eq!(db.metadata().unwrap().len(), 0);
            }
        }
    }
}

#[tokio::test]
async fn rejects_newer_and_unrelated_databases_without_modification() {
    for sql in [
        "PRAGMA application_id=0x4341534b; PRAGMA user_version=99",
        "CREATE TABLE unrelated(value TEXT)",
    ] {
        let dir = tempdir().unwrap();
        let file = dir.path().join("caskhead.sqlite3");
        let mut db = connect(&file).await;
        sqlx::raw_sql(sql).execute(&mut db).await.unwrap();
        db.close().await.unwrap();
        let before = std::fs::read(&file).unwrap();
        assert!(storage::open(dir.path()).await.is_err());
        assert_eq!(std::fs::read(&file).unwrap(), before);
    }
}
