//! #16/#277: exercise first startup after an app upgrade with a populated collection.

use std::{fs, path::Path};

use caskhead::{
    application::{
        bottle, bottle_photo, bottle_revision, create_release_with_bottle, release,
        set_bottle_photo,
    },
    domain::{
        Acquisition, Bottle, BottleContents, BottleId, BottleStatus, Price, ReleaseDetails,
        ReleaseId,
    },
    media::PhotoProcessor,
    storage,
};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";
const OLD_SCHEMA: i64 = 5;
const CURRENT_SCHEMA: i64 = 12;
const BOTTLE: BottleId = BottleId([2; 16]);
const RELEASE: ReleaseId = ReleaseId([1; 16]);

async fn database(dir: &Path, read_only: bool) -> SqlitePool {
    let options = SqliteConnectOptions::new()
        .filename(dir.canonicalize().unwrap().join(DATABASE))
        .read_only(read_only)
        .foreign_keys(true);
    let options = if read_only {
        options
    } else {
        options
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
    };
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .unwrap()
}

fn release_details() -> ReleaseDetails {
    ReleaseDetails {
        name: "Synthetic upgrade rye".into(),
        abv_bp: Some(4500),
        ..Default::default()
    }
}

async fn old_collection(dir: &Path) -> ([Bottle; 2], Vec<u8>) {
    // Build a real historical schema, not a current database with a fake version.
    let pool = database(dir, false).await;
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
    let first = create_release_with_bottle(
        &pool,
        RELEASE,
        &release_details(),
        BOTTLE,
        BottleContents::new(750, 480, BottleStatus::Opened).unwrap(),
        Acquisition {
            purchase_date: Some("2024-02-29".into()),
            cost: Some(Price {
                minor: 3250,
                currency: "USD".into(),
            }),
            location: Some("Synthetic shelf".into()),
        },
    )
    .await
    .unwrap();
    let mut input = Vec::new();
    let mut writer = png::Encoder::new(&mut input, 2, 1).write_header().unwrap();
    writer.write_image_data(&[25, 180]).unwrap();
    writer.finish().unwrap();
    let photo = PhotoProcessor::default().prepare(input).await.unwrap();
    let bytes = photo.png().to_vec();
    let with_photo = set_bottle_photo(&pool, BOTTLE, first.revision, photo)
        .await
        .unwrap();
    let history = [first, with_photo];
    assert_collection(&pool, OLD_SCHEMA, &history, &bytes).await;
    pool.close().await;
    (history, bytes)
}

async fn assert_collection(pool: &SqlitePool, schema: i64, history: &[Bottle; 2], png: &[u8]) {
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(version, schema);
    assert_eq!(
        release(pool, RELEASE).await.unwrap().details,
        release_details()
    );
    assert_eq!(bottle(pool, BOTTLE).await.unwrap(), history[1]);
    for (saved, expected_photo) in history.iter().zip([None, Some(png)]) {
        assert_eq!(
            &bottle_revision(pool, BOTTLE, saved.revision).await.unwrap(),
            saved
        );
        assert_eq!(
            bottle_photo(pool, BOTTLE, saved.revision)
                .await
                .unwrap()
                .as_deref(),
            expected_photo
        );
    }
}

fn snapshot_dirs(dir: &Path) -> Vec<std::path::PathBuf> {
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

#[tokio::test]
async fn populated_collection_upgrades_reopens_and_keeps_a_rollback_copy() {
    let live = tempdir().unwrap();
    let (history, png) = old_collection(live.path()).await;
    let pool = storage::open(live.path()).await.unwrap();
    assert_collection(&pool, CURRENT_SCHEMA, &history, &png).await;
    pool.close().await;

    let snapshots = snapshot_dirs(live.path());
    assert_eq!(snapshots.len(), 1);
    let reopened = storage::open(live.path()).await.unwrap();
    assert_collection(&reopened, CURRENT_SCHEMA, &history, &png).await;
    reopened.close().await;
    assert_eq!(snapshot_dirs(live.path()), snapshots);

    // The completed snapshot contains only SQLite. Roll back into a separate
    // directory with retained photos to check that the old schema is readable.
    let rollback = tempdir().unwrap();
    fs::copy(
        snapshots[0].join("snapshot.sqlite3"),
        rollback.path().join(DATABASE),
    )
    .unwrap();
    let photos = rollback.path().join("photos");
    fs::create_dir(&photos).unwrap();
    for entry in fs::read_dir(live.path().join("photos")).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), photos.join(entry.file_name())).unwrap();
    }
    let prior = database(rollback.path(), true).await;
    assert_collection(&prior, OLD_SCHEMA, &history, &png).await;
    prior.close().await;
}

#[tokio::test]
async fn blocked_upgrade_leaves_original_readable_and_can_retry() {
    let live = tempdir().unwrap();
    let dir = live.path();
    let (history, png) = old_collection(dir).await;
    let original = fs::read(dir.join(DATABASE)).unwrap();

    // Force the real startup path to fail at the SQLite writer reservation.
    // This does not depend on file permissions and makes no changes to the fixture.
    let writer = database(dir, false).await;
    let tx = writer.begin_with("BEGIN IMMEDIATE").await.unwrap();
    let result = storage::open(dir).await;
    let Err(storage::Error::Database(sqlx::Error::Database(error))) = result else {
        panic!("expected SQLite to refuse the upgrade while another writer holds the reservation");
    };
    assert_eq!(
        error.code().as_deref(),
        Some("5"),
        "expected SQLITE_BUSY: {error}"
    );
    tx.rollback().await.unwrap();
    writer.close().await;

    assert_eq!(fs::read(dir.join(DATABASE)).unwrap(), original);
    assert!(snapshot_dirs(dir).is_empty());
    let prior = database(dir, true).await;
    assert_collection(&prior, OLD_SCHEMA, &history, &png).await;
    prior.close().await;

    let retry = storage::open(dir).await.unwrap();
    assert_collection(&retry, CURRENT_SCHEMA, &history, &png).await;
    retry.close().await;
    assert_eq!(snapshot_dirs(dir).len(), 1);
}
