//! #8 (F16/N07): preview independently constructed format-1 archives without
//! migrating the source, changing the live collection, or leaking private paths.
use std::{collections::BTreeMap, fs, path::Path, process::Command};

use serde_json::json;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tempfile::tempdir;

#[path = "support/archive.rs"]
mod fixture;

async fn database(version: usize, alteration: &'static str) -> Vec<u8> {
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
    let migrations = [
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
    for &migration in &migrations[..version] {
        sqlx::raw_sql(migration).execute(&pool).await.unwrap();
    }
    sqlx::raw_sql("INSERT INTO release(id, name) VALUES(zeroblob(16), 'synthetic fixture')")
        .execute(&pool)
        .await
        .unwrap();
    if !alteration.is_empty() {
        sqlx::raw_sql(alteration).execute(&pool).await.unwrap();
    }
    pool.close().await;
    fs::read(path).unwrap()
}

fn tree(dir: &Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
    fn visit(base: &Path, dir: &Path, files: &mut BTreeMap<std::path::PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                files.insert(path.strip_prefix(base).unwrap().to_owned(), Vec::new());
                visit(base, &path, files);
            } else {
                files.insert(
                    path.strip_prefix(base).unwrap().to_owned(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut files = BTreeMap::new();
    visit(dir, dir, &mut files);
    files
}

fn preview(bytes: &[u8], live_db: &[u8], expected_exit: i32) {
    let root = tempdir().unwrap();
    let scratch = root.path().join("private-scratch-parent");
    let live = root.path().join("private-live-collection");
    let archive = root.path().join("private-archive.zip");
    fs::create_dir(&scratch).unwrap();
    fs::create_dir(&live).unwrap();
    fs::write(live.join("caskhead.sqlite3"), live_db).unwrap();
    fs::create_dir(live.join("photos")).unwrap();
    fs::write(live.join("photos/sentinel.png"), b"synthetic live photo").unwrap();
    let before = tree(&live);
    fs::write(&archive, bytes).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .env("TMPDIR", &scratch)
        .env("CASKHEAD_DATA_DIR", &live)
        .args([
            "restore".as_ref(),
            archive.as_os_str(),
            "--preview".as_ref(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(expected_exit),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    if expected_exit == 0 {
        assert!(String::from_utf8_lossy(&output.stdout).contains("Backup verified"));
        assert!(output.stderr.is_empty());
    } else {
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
    assert_eq!(tree(&live), before, "preview must not change live files");
    assert_eq!(
        fs::read(&archive).unwrap(),
        bytes,
        "archive must remain untouched"
    );
    assert_eq!(
        fs::read_dir(&scratch).unwrap().count(),
        0,
        "private scratch must be removed"
    );
    for output in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(output);
        for path in [root.path(), &scratch, &live, &archive] {
            assert!(
                !text.contains(path.to_str().unwrap()),
                "private path disclosed"
            );
        }
        for secret in [
            "private-scratch-parent",
            "private-live-collection",
            "private-archive.zip",
            "synthetic fixture",
            "synthetic live collection",
        ] {
            assert!(!text.contains(secret), "private information disclosed");
        }
    }
}

#[tokio::test]
async fn preview_accepts_schema_5_through_12_archives() {
    // A separate old collection would upgrade if preview opened it for serving.
    let live_db = database(
        5,
        "UPDATE release SET name = 'synthetic live collection', revision = revision + 1",
    )
    .await;
    for version in 5..=12 {
        let db = database(version, "").await;
        let zip = fixture::archive(&db, None, |m| m["schema_version"] = json!(version));
        preview(&zip, &live_db, 0);
    }
}

#[tokio::test]
async fn preview_rejects_inconsistent_or_unsupported_versions_and_ddl() {
    let v4 = database(4, "").await;
    let v5 = database(5, "").await;
    let v6 = database(6, "").await;
    let v5_claiming_v6 = database(5, "PRAGMA user_version=6").await;
    let v6_claiming_v5 = database(6, "PRAGMA user_version=5").await;
    let v5_claiming_v7 = database(5, "PRAGMA user_version=7").await;
    let v7_claiming_v8 = database(7, "PRAGMA user_version=8").await;
    let v8_claiming_v9 = database(8, "PRAGMA user_version=9").await;
    let v9_claiming_v10 = database(9, "PRAGMA user_version=10").await;
    let v10_claiming_v11 = database(10, "PRAGMA user_version=11").await;
    let v11_claiming_v12 = database(11, "PRAGMA user_version=12").await;
    let unsupported = database(12, "PRAGMA user_version=13").await;
    let extra_ddl = database(5, "CREATE TABLE unexpected(id INTEGER)").await;
    let wrong_app = database(5, "PRAGMA application_id=0").await;
    for (db, manifest_version) in [
        (&v5, 6), // valid DDL/header, wrong manifest
        (&v6, 5),
        (&v5_claiming_v6, 6), // header and manifest agree, DDL does not
        (&v6_claiming_v5, 5),
        (&v5_claiming_v6, 5), // DDL and manifest agree, header does not
        (&v4, 4),             // a real, but unsupported historical schema
        (&v5_claiming_v7, 7),
        (&v7_claiming_v8, 8),
        (&v8_claiming_v9, 9),
        (&v9_claiming_v10, 10),
        (&v10_claiming_v11, 11),
        (&v11_claiming_v12, 12),
        (&unsupported, 13),
        (&extra_ddl, 5),
        (&wrong_app, 5),
    ] {
        let zip = fixture::archive(db, None, |m| m["schema_version"] = json!(manifest_version));
        preview(&zip, &v6, 2);
    }
    let unsupported_format = fixture::archive(&v5, None, |m| {
        m["schema_version"] = json!(5);
        m["format_version"] = json!(2);
    });
    preview(&unsupported_format, &v6, 2);

    // An unreadable SQLite file is an operating error, not a failed schema check.
    for (db, version) in [(&v5, 5), (&v6, 6)] {
        let mut bad_header = db.clone();
        bad_header[0] ^= 1;
        let zip = fixture::archive(&bad_header, None, |m| m["schema_version"] = json!(version));
        preview(&zip, &v6, 1);
    }
}
