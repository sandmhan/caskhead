//! #16 #17 (F16/F17/N07): neither recovery to a new folder nor replacement
//! may silently migrate a legacy archive. Upgrade and rollback snapshots are separate.
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use caskhead::storage;
use serde_json::json;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use tempfile::tempdir;

#[path = "support/archive.rs"]
mod fixture;

const MIGRATIONS: [&str; 12] = [
    include_str!("../migrations/001_distillery.sql"),
    include_str!("../migrations/002_origin.sql"),
    include_str!("../migrations/003_inventory.sql"),
    include_str!("../migrations/004_metadata.sql"),
    include_str!("../migrations/005_photo.sql"),
    include_str!("../migrations/006_barcode.sql"),
    include_str!("../migrations/007_tasting.sql"),
    include_str!("../migrations/008_wishlist.sql"),
    include_str!("../migrations/009_wishlist_conversion.sql"),
    include_str!("../migrations/010_flight.sql"),
    include_str!("../migrations/011_infinity.sql"),
    include_str!("../migrations/012_collectible_set.sql"),
];

async fn read_only(path: &Path) -> SqlitePool {
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::new().filename(path).read_only(true))
        .await
        .unwrap()
}

async fn version(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn database(schema: usize, alteration: &'static str) -> Vec<u8> {
    let dir = tempdir().unwrap();
    let path = dir.path().join(fixture::DB);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
    for &migration in &MIGRATIONS[..schema] {
        sqlx::raw_sql(migration).execute(&pool).await.unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO release(id, name) VALUES(zeroblob(16), 'synthetic legacy');
        INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status, cost_minor, currency)
        VALUES(zeroblob(16), zeroblob(16), 750, 750, 'sealed', 1234, 'USD');
        UPDATE bottle SET remaining_ml=500, status='opened', revision=2;",
    )
    .execute(&pool)
    .await
    .unwrap();
    if !alteration.is_empty() {
        sqlx::raw_sql(alteration).execute(&pool).await.unwrap();
    }
    pool.close().await;
    fs::read(path).unwrap()
}

async fn assert_data(pool: &SqlitePool) {
    let row: (String, i64, i64, String, i64, i64, String) = sqlx::query_as(
        "SELECT r.name, b.revision, b.remaining_ml, b.status, h.remaining_ml, b.cost_minor, b.currency
         FROM release r JOIN bottle b ON b.release_id=r.id
         JOIN bottle_history h ON h.bottle_id=b.id AND h.revision=1",
    ).fetch_one(pool).await.unwrap();
    assert_eq!(
        row,
        (
            "synthetic legacy".into(),
            2,
            500,
            "opened".into(),
            750,
            1234,
            "USD".into()
        )
    );
}

// Include directories and every file so retention is checked before SQLite is
// opened again (which may itself create coordination files).
fn tree(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn visit(root: &Path, dir: &Path, entries: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap().to_owned();
            if entry.file_type().unwrap().is_dir() {
                entries.insert(relative, None);
                visit(root, &path, entries);
            } else {
                assert!(entry.file_type().unwrap().is_file());
                entries.insert(relative, Some(fs::read(path).unwrap()));
            }
        }
    }
    let mut entries = BTreeMap::new();
    visit(root, root, &mut entries);
    entries
}

fn replace(root: &Path, input: &Path, live: &Path, previous: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .current_dir(root)
        .env("TMPDIR", root)
        .env("CASKHEAD_DATA_DIR", root.join("unused-config"))
        .arg("restore")
        .arg(input)
        .arg("--replace")
        .arg(live)
        .arg("--keep-original")
        .arg(previous)
        .arg("--yes")
        .output()
        .unwrap()
}

async fn original(root: &Path) -> (PathBuf, Vec<u8>) {
    let live = root.join("live");
    fs::create_dir(&live).unwrap();
    let db = database(
        12,
        "UPDATE release SET name='distinct current collection', revision=revision+1",
    )
    .await;
    fs::write(live.join(fixture::DB), &db).unwrap();
    fs::create_dir(live.join("photos")).unwrap();
    fs::write(live.join("local-note"), b"retain original data").unwrap();
    (live, db)
}

#[tokio::test]
async fn cli_replaces_with_each_supported_schema_and_retains_the_original() {
    for schema in 5..=12 {
        let root = tempdir().unwrap();
        let (live, original_db) = original(root.path()).await;
        let original_tree = tree(&live);
        let incoming = database(schema, "").await;
        assert_ne!(incoming, original_db);
        let bytes = fixture::archive(&incoming, None, |m| m["schema_version"] = json!(schema));
        let input = root.path().join("backup.zip");
        let previous = root.path().join("previous");
        fs::write(&input, &bytes).unwrap();

        let out = replace(root.path(), &input, &live, &previous);
        assert_eq!(out.status.code(), Some(0), "schema {schema}: {out:?}");
        assert_eq!(
            out.stdout,
            b"Backup restored; original collection retained.\n"
        );
        assert!(out.stderr.is_empty(), "schema {schema}: {out:?}");
        assert_eq!(tree(&previous), original_tree, "schema {schema}");
        assert_eq!(fs::read(previous.join(fixture::DB)).unwrap(), original_db);
        assert_eq!(fs::read(live.join(fixture::DB)).unwrap(), incoming);
        assert_eq!(fs::read(&input).unwrap(), bytes);
        assert!(!live.join("local-note").exists());
        assert!(!fs::read_dir(&live).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("pre-upgrade-")
        }));
        let restored = read_only(&live.join(fixture::DB)).await;
        assert_eq!(version(&restored).await, schema as i64);
        assert_data(&restored).await;
        restored.close().await;
    }
}

#[tokio::test]
async fn cli_rejects_future_and_mismatched_schemas_without_replacing() {
    for (schema, alteration, manifest) in [
        (12, "PRAGMA user_version=13", 13),
        (5, "", 6),
        (5, "PRAGMA user_version=6", 6),
    ] {
        let root = tempdir().unwrap();
        let (live, _) = original(root.path()).await;
        let before = tree(&live);
        let db = database(schema, alteration).await;
        let bytes = fixture::archive(&db, None, |m| m["schema_version"] = json!(manifest));
        let input = root.path().join("backup.zip");
        let previous = root.path().join("previous");
        fs::write(&input, &bytes).unwrap();

        let out = replace(root.path(), &input, &live, &previous);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        assert!(!out.stderr.is_empty(), "{out:?}");
        assert_eq!(tree(&live), before);
        assert_eq!(fs::read(&input).unwrap(), bytes);
        assert!(!previous.exists());
    }
}

#[tokio::test]
async fn restores_supported_schemas_without_opening_or_migrating_them() {
    let root = tempdir().unwrap();
    for schema in 5..=12 {
        let db = database(schema, "").await;
        let bytes = fixture::archive(&db, None, |m| m["schema_version"] = json!(schema));
        let input = root.path().join(format!("{schema}.zip"));
        let dest = root.path().join(format!("restore-{schema}"));
        fs::write(&input, &bytes).unwrap();
        storage::restore_new(&input, &dest).await.unwrap();
        let restored = read_only(&dest.join(fixture::DB)).await;
        assert_eq!(version(&restored).await, schema as i64);
        assert_data(&restored).await;
        restored.close().await;
        assert!(!fs::read_dir(&dest).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("pre-upgrade-")
        }));
        assert_eq!(fs::read(&input).unwrap(), bytes);
    }
}

#[tokio::test]
async fn schema_five_is_upgraded_only_on_explicit_open_and_snapshot_preserves_data() {
    let root = tempdir().unwrap();
    let db = database(5, "").await;
    let bytes = fixture::archive(&db, None, |m| m["schema_version"] = json!(5));
    let input = root.path().join("legacy.zip");
    let dest = root.path().join("restored");
    fs::write(&input, &bytes).unwrap();
    storage::restore_new(&input, &dest).await.unwrap();
    let old = read_only(&dest.join(fixture::DB)).await;
    assert_eq!(version(&old).await, 5);
    assert_data(&old).await;
    old.close().await;

    let upgraded = storage::open(&dest).await.unwrap();
    assert_eq!(version(&upgraded).await, 12);
    assert_data(&upgraded).await;
    upgraded.close().await;
    let reopened = storage::open(&dest).await.unwrap();
    assert_eq!(version(&reopened).await, 12);
    assert_data(&reopened).await;
    reopened.close().await;

    let snapshots: Vec<_> = fs::read_dir(&dest)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("pre-upgrade-")
                && p.join("snapshot.sqlite3").is_file()
        })
        .collect();
    assert_eq!(snapshots.len(), 1);
    let snapshot = read_only(&snapshots[0].join("snapshot.sqlite3")).await;
    assert_eq!(version(&snapshot).await, 5);
    assert_data(&snapshot).await;
    snapshot.close().await;
    assert_eq!(fs::read(&input).unwrap(), bytes);
}

#[tokio::test]
async fn restores_a_checkpointed_wal_database_without_publishing_sidecars() {
    let root = tempdir().unwrap();
    // Closing the only writer checkpoints this database. The WAL header
    // remains, but the main file contains all committed data.
    let db = database(5, "PRAGMA journal_mode=WAL").await;
    assert_eq!(&db[18..20], &[2, 2], "expected a WAL-mode database");
    let bytes = fixture::archive(&db, None, |m| m["schema_version"] = json!(5));
    let input = root.path().join("checkpointed.zip");
    let dest = root.path().join("recovered");
    fs::write(&input, &bytes).unwrap();

    storage::restore_new(&input, &dest).await.unwrap();

    let mut names: Vec<_> = fs::read_dir(&dest)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort_unstable();
    assert_eq!(names, [fixture::DB, "photos"]);
    assert_eq!(fs::read(dest.join(fixture::DB)).unwrap(), db);
    assert_eq!(fs::read(&input).unwrap(), bytes);
}

#[tokio::test]
async fn rejects_unsupported_versions_and_disagreeing_headers_without_publishing() {
    let root = tempdir().unwrap();
    for (i, (schema, alteration, manifest)) in [
        (4, "", 4),
        (12, "PRAGMA user_version=13", 13),
        (5, "", 6),
        (5, "PRAGMA user_version=6", 5),
        (5, "PRAGMA user_version=6", 6),
        (5, "PRAGMA application_id=0", 5),
    ]
    .into_iter()
    .enumerate()
    {
        let db = database(schema, alteration).await;
        let bytes = fixture::archive(&db, None, |m| m["schema_version"] = json!(manifest));
        let input = root.path().join(format!("bad-{i}.zip"));
        let dest = root.path().join(format!("bad-{i}-dest"));
        fs::write(&input, &bytes).unwrap();
        assert!(
            storage::restore_new(&input, &dest).await.is_err(),
            "case {i}"
        );
        assert!(
            !dest.exists(),
            "failed verification published destination in case {i}"
        );
        assert_eq!(fs::read(&input).unwrap(), bytes, "case {i}");
    }
}
