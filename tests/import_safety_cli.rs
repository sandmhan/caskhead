//! Partial #15 (F14/F17): confirmed import safety at the binary boundary.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use caskhead::storage;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";
const HEADER: &str = "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes\r\n";
const ROW: &str = "00000000-0000-0000-0000-000000000001,00000000-0000-0000-0000-000000000002,private-brand,private-name,,,,,,,,750,750,sealed,,,,private-location,[],private-note\r\n";

fn command(root: &Path, live: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    command
        .current_dir(root)
        .env("CASKHEAD_DATA_DIR", live)
        .env("TMPDIR", root)
        .args([
            "import",
            "private-input.csv",
            "--yes",
            "--duplicates",
            "reject",
            "--json",
        ]);
    command
}

fn input(root: &Path) -> Vec<u8> {
    let bytes = format!("{HEADER}{ROW}").into_bytes();
    fs::write(root.join("private-input.csv"), &bytes).unwrap();
    bytes
}

fn assert_redacted(root: &Path, output: &Output) {
    for stream in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(
            !text.contains(root.to_str().unwrap()),
            "path disclosed: {text}"
        );
        for value in ["private-", "00000000-0000-0000-0000-00000000000"] {
            assert!(!text.contains(value), "private value disclosed: {text}");
        }
    }
}

fn assert_rejected(root: &Path, output: &Output) {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
    assert_redacted(root, output);
}

#[tokio::test]
async fn confirmed_import_rejects_legacy_database_without_migration() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-collection");
    fs::create_dir(&live).unwrap();
    let database = live.join(DATABASE);
    let mut db = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&database)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    sqlx::raw_sql(include_str!("../fixtures/storage-v1.sql"))
        .execute(&mut db)
        .await
        .unwrap();
    db.close().await.unwrap();
    let before = fs::read(&database).unwrap();
    assert_eq!(&before[60..64], &1u32.to_be_bytes());
    let csv = input(root);

    assert_rejected(root, &command(root, &live).output().unwrap());
    assert_eq!(fs::read(&database).unwrap(), before);
    assert_eq!(fs::read(root.join("private-input.csv")).unwrap(), csv);
    assert!(!live.join(format!("{DATABASE}-wal")).exists());
    // No backup or other migration artifact may be created either.
    assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
}

#[tokio::test]
async fn confirmed_import_rejects_newer_schema_present_only_in_active_wal() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-collection");
    let pool = storage::open(&live).await.unwrap();
    let database = live.join(DATABASE);
    let wal = live.join(format!("{DATABASE}-wal"));
    let before = fs::read(&database).unwrap();
    // The pool remains open so SQLite cannot checkpoint the newer header.
    sqlx::query("PRAGMA user_version = 2147483647")
        .execute(&pool)
        .await
        .unwrap();
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(version, 2147483647);
    assert_ne!(&before[60..64], &2147483647u32.to_be_bytes());
    assert_eq!(fs::read(&database).unwrap(), before);
    let wal_before = fs::read(&wal).unwrap();
    assert!(!wal_before.is_empty());
    let csv = input(root);

    assert_rejected(root, &command(root, &live).output().unwrap());
    assert_eq!(fs::read(&database).unwrap(), before);
    assert_eq!(fs::read(&wal).unwrap(), wal_before);
    for entry in fs::read_dir(&live).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(
            [DATABASE, "caskhead.sqlite3-wal", "caskhead.sqlite3-shm"]
                .iter()
                .any(|expected| name == *expected),
            "unexpected migration artifact: {name:?}"
        );
    }
    assert_eq!(fs::read(root.join("private-input.csv")).unwrap(), csv);
    let version_after: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(version_after, version);
    pool.close().await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn confirmed_import_reports_committed_when_stdout_fails() {
    use std::process::Stdio;

    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-collection");
    storage::open(&live).await.unwrap().close().await;
    let csv = input(root);
    let full = fs::File::options().write(true).open("/dev/full").unwrap();
    let output = command(root, &live)
        .stdout(Stdio::from(full))
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("committed"));
    assert_redacted(root, &output);
    assert_eq!(fs::read(root.join("private-input.csv")).unwrap(), csv);

    // Reopen independently to distinguish an output failure after commit from
    // a failed import. Check the synthetic identities and actual field values.
    let pool = storage::open_current_read_only(&live).await.unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM bottle b JOIN release r ON r.id = b.release_id \
         WHERE b.id = ? AND r.id = ? AND r.name = 'private-name' \
         AND b.location = 'private-location' AND r.notes = 'private-note'",
    )
    .bind(1u128.to_be_bytes().to_vec())
    .bind(2u128.to_be_bytes().to_vec())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
    pool.close().await;
}
