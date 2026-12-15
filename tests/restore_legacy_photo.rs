//! Partial #8/#16/#17 (F16, F17, N07): verify and replace from a format 1,
//! schema 5 ZIP without migrating photo history until an explicit open.
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use caskhead::{
    application::{
        BottleChange, bottle, bottle_photo, bottle_revision, change_bottle,
        create_release_with_bottle, set_bottle_photo,
    },
    domain::{
        Acquisition, Bottle, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId,
    },
    media::{Photo, PhotoProcessor},
    storage::{self, Error},
};
use serde_json::json;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use tempfile::tempdir;

#[path = "support/archive.rs"]
mod fixture;
#[path = "restore_legacy_photo/refusal.rs"]
mod refusal;
#[path = "support/snapshot.rs"]
mod snapshot;
use fixture::{DB, archive};

#[tokio::test]
async fn verifies_schema_5_photo_history_before_explicit_scratch_upgrade() {
    let legacy = legacy_photo().await;
    let parent = tempdir().unwrap();
    let input = parent.path().join("schema-5.zip");
    let bytes = legacy.zip(&legacy.png);
    fs::write(&input, &bytes).unwrap();

    let scratch = storage::restore_scratch(&input, parent.path())
        .await
        .expect("a format 1 ZIP from schema 5 can be verified without upgrading it");
    assert_eq!(fs::read(scratch.path().join(DB)).unwrap(), legacy.db);
    let old = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(database_options(scratch.path()).read_only(true))
        .await
        .unwrap();
    assert_schema(&old, 5).await;
    legacy.assert_history(&old).await;
    old.close().await;

    let upgraded = storage::open(scratch.path()).await.unwrap();
    assert_schema(&upgraded, 12).await;
    legacy.assert_history(&upgraded).await;
    upgraded.close().await;
    scratch.close().unwrap();

    assert_eq!(fs::read(&input).unwrap(), bytes);
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn rejects_schema_5_zip_with_photo_mismatching_the_database() {
    let legacy = legacy_photo().await;
    let parent = tempdir().unwrap();
    let control = parent.path().join("schema-5.zip");
    let control_bytes = legacy.zip(&legacy.png);
    fs::write(&control, &control_bytes).unwrap();
    storage::restore_scratch(&control, parent.path())
        .await
        .expect("the same database verifies with its original photo")
        .close()
        .unwrap();

    let input = parent.path().join("mismatched-photo.zip");
    let replacement = picture(99).await;
    assert_ne!(replacement.png(), legacy.png.as_slice());
    // Same path and dimensions, valid canonical PNG, matching ZIP CRC and
    // manifest checksum. Only the photo hash recorded in the DB disagrees.
    let bytes = legacy.zip(replacement.png());
    fs::write(&input, &bytes).unwrap();
    let error = storage::restore_scratch(&input, parent.path())
        .await
        .unwrap_err();
    assert!(matches!(error, Error::InvalidBackup), "{error:?}");
    assert_eq!(fs::read(&input).unwrap(), bytes);
    assert_eq!(fs::read(&control).unwrap(), control_bytes);
    assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 2);
}

#[tokio::test]
async fn cli_replace_keeps_schema_five_photo_history_until_explicit_upgrade() {
    let legacy = legacy_photo().await;
    let parent = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let root = parent.path();
    let input = root.join("schema-5.zip");
    let live = root.join("live");
    let previous = root.join("previous");
    let bytes = legacy.zip(&legacy.png);
    fs::write(&input, &bytes).unwrap();

    // Give the stopped collection a distinct database and a file outside the ZIP.
    let original = storage::open(&live).await.unwrap();
    close_original(original, &live).await;
    fs::create_dir(live.join("local-notes")).unwrap();
    fs::write(
        live.join("local-notes/original.txt"),
        b"synthetic file from the stopped collection\n",
    )
    .unwrap();
    let original_tree = snapshot::tree(&live);

    let out = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .current_dir(root)
        .env("TMPDIR", root)
        .env("CASKHEAD_DATA_DIR", root.join("unused-configured-dir"))
        .args([
            "restore",
            "schema-5.zip",
            "--replace",
            "live",
            "--keep-original",
            "previous",
            "--yes",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report, json!({"replaced": true}));

    assert!(
        fs::read(live.join(DB)).unwrap() == legacy.db,
        "restored database bytes changed"
    );
    assert!(!live.join("local-notes").exists());
    let mut names: Vec<_> = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["live", "previous", "schema-5.zip"]);
    assert!(
        upgrade_snapshots(&live).is_empty(),
        "replacement must not create an upgrade snapshot"
    );
    let read_only = async |dir: &Path| {
        SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(database_options(dir).read_only(true).immutable(true))
            .await
            .unwrap()
    };
    let old = read_only(&live).await;
    assert_schema(&old, 5).await;
    legacy.assert_history(&old).await;
    old.close().await;

    let upgraded = storage::open(&live).await.unwrap();
    assert_schema(&upgraded, 12).await;
    legacy.assert_history(&upgraded).await;
    upgraded.close().await;

    // A completed upgrade snapshot is database-only. Reconstruct a private
    // schema 5 copy with the retained PNG, not the upgraded database or ZIP.
    let snapshots = upgrade_snapshots(&live);
    assert_eq!(snapshots.len(), 1, "expected one upgrade snapshot");
    let rollback = tempfile::tempdir_in(root).unwrap();
    fs::copy(
        snapshots[0].join("snapshot.sqlite3"),
        rollback.path().join(DB),
    )
    .expect("the completed upgrade snapshot must be present");
    fs::create_dir(rollback.path().join("photos")).unwrap();
    fs::copy(
        live.join(&legacy.photo_path),
        rollback.path().join(&legacy.photo_path),
    )
    .unwrap();
    let rolled_back = read_only(rollback.path()).await;
    assert_schema(&rolled_back, 5).await;
    legacy.assert_history(&rolled_back).await;
    rolled_back.close().await;

    assert!(
        snapshot::tree(&previous) == original_tree,
        "retained original tree changed during replacement or the later upgrade"
    );
    assert!(fs::read(&input).unwrap() == bytes, "input ZIP changed");
}

// SQLx background tasks can retain the shared directory lease after close.
async fn close_original(pool: SqlitePool, live: &Path) {
    use std::{fs::TryLockError, time::Duration};
    pool.close().await;
    drop(pool);
    let dir = fs::File::open(live).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match dir.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => {
                    tokio::time::sleep(Duration::from_millis(10)).await
                }
                Err(error) => panic!("failed to probe original collection lease: {error}"),
            }
        }
    })
    .await
    .expect("stopped collection still held a shared lease");
}

fn upgrade_snapshots(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("pre-upgrade-")
        })
        .collect()
}

struct LegacyPhoto {
    db: Vec<u8>,
    photo_path: String,
    png: Vec<u8>,
    history: [Bottle; 3],
}

impl LegacyPhoto {
    fn zip(&self, png: &[u8]) -> Vec<u8> {
        archive(&self.db, Some((&self.photo_path, png)), |manifest| {
            manifest["schema_version"] = json!(5);
        })
    }

    async fn assert_history(&self, pool: &SqlitePool) {
        let id = self.history[0].id;
        assert_eq!(bottle(pool, id).await.unwrap(), self.history[2]);
        for (saved, expected_png) in
            self.history
                .iter()
                .zip([None, Some(self.png.as_slice()), Some(self.png.as_slice())])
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
}

fn database_options(dir: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(dir.canonicalize().unwrap().join(DB))
        .foreign_keys(true)
}

async fn legacy_photo() -> LegacyPhoto {
    let source = tempdir().unwrap();
    // Replay the real historical DDL, not the current schema with a changed
    // version header. Do not use storage::open or the current ZIP writer here.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(database_options(source.path()).create_if_missing(true))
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
    assert_schema(&pool, 5).await;
    let initial = create_release_with_bottle(
        &pool,
        ReleaseId([1; 16]),
        &ReleaseDetails {
            name: "Synthetic legacy photo".into(),
            ..Default::default()
        },
        BottleId([2; 16]),
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    let photo = picture(7).await;
    let png = photo.png().to_vec();
    let attached = set_bottle_photo(&pool, initial.id, initial.revision, photo)
        .await
        .unwrap();
    let archived = change_bottle(&pool, attached.id, attached.revision, BottleChange::Archive)
        .await
        .unwrap();
    let history = [initial, attached, archived];
    assert_eq!(history.each_ref().map(|saved| saved.revision), [1, 2, 3]);
    assert!(history[2].archived);
    let photo_path: String = sqlx::query_scalar("SELECT relative_path FROM photo")
        .fetch_one(&pool)
        .await
        .unwrap();
    pool.close().await;
    assert_eq!(fs::read(source.path().join(&photo_path)).unwrap(), png);
    let db = fs::read(source.path().join(DB)).unwrap();
    source.close().unwrap();
    LegacyPhoto {
        db,
        photo_path,
        png,
        history,
    }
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
    assert_eq!(has_barcode, expected >= 6, "barcode table");
    let has_tasting: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'tasting')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(has_tasting, expected >= 7, "tasting table");
    let has_wishlist: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = 'wishlist' AND type = 'table')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(has_wishlist, expected >= 8, "wishlist table");
    let has_conversion: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = 'wishlist_conversion' AND type = 'table')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(has_conversion, expected >= 9, "conversion table");
}
