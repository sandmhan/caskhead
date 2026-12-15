//! F10/F17: statistics refuse unsafe inputs and never modify the live store.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use caskhead::storage;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

#[cfg(target_os = "linux")]
use std::{fs::File, process::Stdio};

const DB: &str = "caskhead.sqlite3";

fn command(root: &Path, live: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    cmd.current_dir(root)
        .env("CASKHEAD_DATA_DIR", live)
        .env("TMPDIR", root)
        .args(args);
    cmd
}

fn run(root: &Path, live: &Path, args: &[&str]) -> Output {
    command(root, live, args).output().unwrap()
}

fn failure(root: &Path, out: &Output, code: i32) {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(!out.stderr.is_empty(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(!text.contains("private-"), "{text}");
    assert!(!text.contains(root.to_str().unwrap()), "{text}");
}

#[test]
fn stats_help_is_discoverable_without_opening_storage() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-missing");
    for (args, expected) in [
        (&["collection", "--help"][..], "summarize"),
        (&["collection", "stats", "--help"][..], "--json"),
    ] {
        let out = run(root, &live, args);
        assert!(out.status.success(), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        let help = String::from_utf8(out.stdout).unwrap();
        assert!(help.contains("stats"), "{help}");
        assert!(help.to_ascii_lowercase().contains(expected), "{help}");
        assert!(!live.exists());
    }
}

#[test]
fn invalid_flags_fail_before_storage_access_with_fixed_redacted_diagnostics() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-missing");
    for args in [
        &["collection", "stats", "private-extra"][..],
        &["collection", "stats", "--private-unknown"],
        &["collection", "stats", "--json", "--json"],
        &["collection", "stats", "--json=private-value"],
        &["collection", "stats", "--json", "private-extra"],
        &["collection", "stats", "--tag", "private-tag"],
        &["collection", "stats", "--page", "2"],
        &["collection", "stats", "--include-archived"],
    ] {
        failure(root, &run(root, &live, args), 2);
        assert!(!live.exists(), "storage created for {args:?}");
    }
    let a = run(root, &live, &["collection", "stats", "private-first"]);
    let b = run(root, &live, &["collection", "stats", "private-second"]);
    failure(root, &a, 2);
    failure(root, &b, 2);
    assert_eq!(a.stderr, b.stderr);
}

#[tokio::test]
async fn absent_invalid_old_and_newer_stores_are_not_created_or_migrated() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    let variants: &[&[&str]] = &[&["collection", "stats"], &["collection", "stats", "--json"]];
    for args in variants {
        failure(root, &run(root, &live, args), 1);
        assert!(!live.exists());
    }
    fs::create_dir(&live).unwrap();
    for args in variants {
        failure(root, &run(root, &live, args), 1);
        assert_eq!(fs::read_dir(&live).unwrap().count(), 0);
    }
    let database = live.join(DB);
    fs::write(&database, b"private-invalid-database").unwrap();
    for args in variants {
        failure(root, &run(root, &live, args), 1);
        assert_eq!(fs::read(&database).unwrap(), b"private-invalid-database");
        assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
    }
    fs::remove_file(&database).unwrap();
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
    for args in variants {
        failure(root, &run(root, &live, args), 1);
        assert_eq!(fs::read(&database).unwrap(), before);
        assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
    }

    fs::remove_file(&database).unwrap();
    storage::open(&live).await.unwrap().close().await;
    let mut db = SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(&database))
        .await
        .unwrap();
    // Exercise a single-file database here: even read-only opens of WAL
    // databases can create coordination files. Test live WAL separately.
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode = DELETE")
        .fetch_one(&mut db)
        .await
        .unwrap();
    assert_eq!(mode, "delete");
    sqlx::query("PRAGMA user_version = 2147483647")
        .execute(&mut db)
        .await
        .unwrap();
    db.close().await.unwrap();
    let before = fs::read(&database).unwrap();
    assert_eq!(&before[60..64], &2147483647u32.to_be_bytes());
    for args in variants {
        failure(root, &run(root, &live, args), 1);
        assert_eq!(fs::read(&database).unwrap(), before);
        assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
    }

    // A path change must not alter the fixed storage diagnostic.
    let other = root.join("private-other-missing");
    for args in variants {
        let a = run(root, &live, args);
        let b = run(root, &other, args);
        failure(root, &a, 1);
        failure(root, &b, 1);
        assert_eq!(a.stderr, b.stderr);
    }
}

#[tokio::test]
async fn stats_refuse_a_newer_schema_in_the_active_wal() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let pool = storage::open(root).await.unwrap();
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&pool)
        .await
        .unwrap();
    let db = root.join(DB);
    let before = fs::read(&db).unwrap();
    sqlx::query("PRAGMA user_version = 2147483647")
        .execute(&pool)
        .await
        .unwrap();
    let wal = root.join(format!("{DB}-wal"));
    let wal_before = fs::read(&wal).unwrap();
    assert!(!wal_before.is_empty());
    for args in [
        &["collection", "stats"][..],
        &["collection", "stats", "--json"],
    ] {
        failure(root, &run(root, root, args), 1);
        assert_eq!(fs::read(&db).unwrap(), before);
        assert_eq!(fs::read(&wal).unwrap(), wal_before);
    }
    pool.close().await;
}

#[tokio::test]
async fn invalid_catalog_label_aborts_the_whole_report_without_echoing_data() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let pool = storage::open(root).await.unwrap();
    sqlx::query("INSERT INTO release (id, name, type) VALUES (zeroblob(16), 'private-name', ?)")
        .bind("private-type".repeat(50))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
         VALUES (zeroblob(16), zeroblob(16), 750, 750, 'sealed')",
    )
    .execute(&pool)
    .await
    .unwrap();
    for args in [
        &["collection", "stats"][..],
        &["collection", "stats", "--json"],
    ] {
        let out = run(root, root, args);
        failure(root, &out, 1);
        assert_eq!(
            out.stderr,
            b"caskhead: could not read collection statistics\n"
        );
    }
    pool.close().await;
}

#[tokio::test]
async fn successful_stats_preserve_database_and_active_wal_bytes_in_both_modes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let pool = storage::open(root).await.unwrap();
    // Keep the writer alive and the committed data in its WAL during both reads.
    sqlx::raw_sql(
        "INSERT INTO release (id, name, notes)
         VALUES (zeroblob(16), 'Synthetic release', 'private-release-note');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location)
         VALUES (zeroblob(16), zeroblob(16), 750, 750, 'sealed', 'private-shelf');
         INSERT INTO tasting (id, bottle_id, date, nose)
         VALUES (zeroblob(16), zeroblob(16), '2024-01-01', 'private-observation');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let database = root.join(DB);
    let wal = root.join(format!("{DB}-wal"));
    let db_before = fs::read(&database).unwrap();
    let wal_before = fs::read(&wal).unwrap();
    assert!(!wal_before.is_empty());
    for args in [
        &["collection", "stats"][..],
        &["collection", "stats", "--json"],
    ] {
        let out = run(root, root, args);
        assert!(out.status.success(), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        assert!(out.stdout.ends_with(b"\n"), "{out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        for secret in [
            "private-release-note",
            "private-shelf",
            "private-observation",
        ] {
            assert!(!text.contains(secret), "private details leaked: {text}");
        }
        assert_eq!(fs::read(&database).unwrap(), db_before);
        assert_eq!(fs::read(&wal).unwrap(), wal_before);
    }
    pool.close().await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn failed_stdout_is_an_operation_failure_in_both_modes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    storage::open(&live).await.unwrap().close().await;
    for args in [
        &["collection", "stats"][..],
        &["collection", "stats", "--json"],
    ] {
        let full = File::options().write(true).open("/dev/full").unwrap();
        let out = command(root, &live, args)
            .stdout(Stdio::from(full))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        failure(root, &out, 1);
        assert_eq!(
            out.stderr,
            b"caskhead: could not write collection statistics\n"
        );
    }
}
