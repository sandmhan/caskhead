//! #10 (F06/F16): introducing barcode mappings must preserve both PNG versions
//! and their bottle revisions through startup, independent v5 recovery, and a ZIP round trip.

use std::{fs, path::Path};

use caskhead::{
    application::{
        bottle, bottle_photo, bottle_revision, create_release_with_bottle, set_bottle_photo,
    },
    domain::{
        Acquisition, Bottle, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId,
    },
    media::{Photo, PhotoProcessor},
    storage,
};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";

#[tokio::test]
async fn barcode_upgrade_preserves_photo_history_through_recovery_and_restore() {
    let live = tempdir().unwrap();
    let old = create_v5(live.path()).await;
    assert_schema(&old, 5).await;
    let initial = create_release_with_bottle(
        &old,
        ReleaseId([1; 16]),
        &ReleaseDetails {
            name: "Synthetic photo upgrade".into(),
            ..Default::default()
        },
        BottleId([2; 16]),
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    let first = picture(7).await;
    let replacement = picture(99).await;
    let expected_pngs = [first.png().to_vec(), replacement.png().to_vec()];
    assert_ne!(expected_pngs[0], expected_pngs[1]);
    let attached = set_bottle_photo(&old, initial.id, initial.revision, first)
        .await
        .unwrap();
    let replaced = set_bottle_photo(&old, attached.id, attached.revision, replacement)
        .await
        .unwrap();
    let history = [initial, attached, replaced];
    assert_eq!(history.each_ref().map(|saved| saved.revision), [1, 2, 3]);
    assert_preserved(&old, &history, &expected_pngs).await;
    old.close().await;

    let upgraded = storage::open(live.path()).await.unwrap();
    assert_schema(&upgraded, 11).await;
    assert_preserved(&upgraded, &history, &expected_pngs).await;
    upgraded.close().await;

    // An upgrade snapshot is database-only. Rebuild a separate v5 collection
    // using the snapshot and the retained files, never the upgraded database.
    let snapshots: Vec<_> = fs::read_dir(live.path())
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("pre-upgrade-")
        })
        .collect();
    assert_eq!(snapshots.len(), 1);
    let recovery = tempdir().unwrap();
    fs::copy(
        snapshots[0].path().join("snapshot.sqlite3"),
        recovery.path().join(DATABASE),
    )
    .unwrap();
    let recovered_photos = recovery.path().join("photos");
    fs::create_dir(&recovered_photos).unwrap();
    let retained: Vec<_> = fs::read_dir(live.path().join("photos"))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(retained.len(), 2);
    for photo in retained {
        fs::copy(photo.path(), recovered_photos.join(photo.file_name())).unwrap();
    }
    live.close().unwrap();

    // Inspect the restored v5 snapshot before calling the automatic upgrader.
    let old = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(database_options(recovery.path()).read_only(true))
        .await
        .unwrap();
    assert_schema(&old, 5).await;
    assert_preserved(&old, &history, &expected_pngs).await;
    old.close().await;

    let upgraded = storage::open(recovery.path()).await.unwrap();
    assert_schema(&upgraded, 11).await;
    assert_preserved(&upgraded, &history, &expected_pngs).await;
    let backup = tempdir().unwrap();
    let zip = backup.path().join("cellar.zip");
    storage::backup_zip(&upgraded, &zip).await.unwrap();
    upgraded.close().await;
    recovery.close().unwrap();

    let scratch = storage::restore_scratch(&zip, backup.path()).await.unwrap();
    let restored = storage::open(scratch.path()).await.unwrap();
    assert_schema(&restored, 11).await;
    assert_preserved(&restored, &history, &expected_pngs).await;
    restored.close().await;
}

fn database_options(dir: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(dir.canonicalize().unwrap().join(DATABASE))
        .foreign_keys(true)
}

async fn create_v5(dir: &Path) -> SqlitePool {
    // storage::open would upgrade during fixture creation. Replay only the
    // historical SQL to build a real v5 schema, without spoofing user_version.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            database_options(dir)
                .create_if_missing(true)
                .journal_mode(SqliteJournalMode::Wal),
        )
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    for migration in [
        include_str!("../migrations/001_distillery.sql"),
        include_str!("../migrations/002_origin.sql"),
        include_str!("../migrations/003_inventory.sql"),
        include_str!("../migrations/004_metadata.sql"),
        include_str!("../migrations/005_photo.sql"),
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();
    pool
}

async fn picture(value: u8) -> Photo {
    let mut input = Vec::new();
    let mut writer = png::Encoder::new(&mut input, 2, 1).write_header().unwrap();
    writer.write_image_data(&[0, value]).unwrap();
    writer.finish().unwrap();
    PhotoProcessor::default().prepare(input).await.unwrap()
}

async fn assert_schema(pool: &SqlitePool, expected: i64) {
    let actual: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(actual, expected, "database schema version");
    let has_barcode: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'barcode')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(
        has_barcode,
        expected >= 6,
        "schema {expected}: barcode table"
    );
}

async fn assert_preserved(pool: &SqlitePool, history: &[Bottle; 3], pngs: &[Vec<u8>; 2]) {
    let id = history[0].id;
    assert_eq!(bottle(pool, id).await.unwrap(), history[2]);
    for (saved, expected_png) in
        history
            .iter()
            .zip([None, Some(pngs[0].as_slice()), Some(pngs[1].as_slice())])
    {
        let revision = saved.revision;
        assert_eq!(&bottle_revision(pool, id, revision).await.unwrap(), saved);
        assert_eq!(
            bottle_photo(pool, id, revision).await.unwrap().as_deref(),
            expected_png,
            "photo at bottle revision {revision}"
        );
    }
}
