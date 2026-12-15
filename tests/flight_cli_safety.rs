//! F11/F17 (#17): private flight generation is read-only and fails safely.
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
const ELIGIBLE: &str = "
    INSERT INTO release (id, name, type, notes)
    VALUES (zeroblob(16), 'Synthetic rye', 'Rye', 'private-release-note');
    INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location)
    VALUES (unhex(printf('%032x', 1)), zeroblob(16), 750, 200, 'opened', 'private-shelf'),
           (unhex(printf('%032x', 2)), zeroblob(16), 750, 300, 'opened', 'private-shelf');";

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
fn flight_help_marks_the_command_private_without_opening_storage() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-missing");
    for (args, expected) in [
        (&["--help"][..], &["tasting", "private flight"][..]),
        (&["tasting", "--help"][..], &["generate"][..]),
        (
            &["tasting", "generate", "--help"][..],
            &[
                "Host only",
                "--count",
                "--search",
                "--type",
                "--location",
                "--tag",
                "--json",
            ][..],
        ),
    ] {
        let out = run(root, &live, args);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        let help = String::from_utf8(out.stdout).unwrap();
        for needle in expected {
            assert!(help.contains(needle), "missing {needle} in {help}");
        }
        assert!(!live.exists());
    }
}

#[test]
fn invalid_arguments_are_usage_errors_before_storage_and_are_redacted() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-missing");
    for args in [
        &["tasting", "generate"][..],
        &["tasting", "generate", "--count"],
        &["tasting", "generate", "--count", "1"],
        &["tasting", "generate", "--count", "25"],
        &["tasting", "generate", "--count", "private-count"],
        &["tasting", "generate", "--count", "2", "private-extra"],
        &["tasting", "generate", "--count", "2", "--private-unknown"],
        &["tasting", "generate", "--count", "2", "--count", "3"],
        &["tasting", "generate", "--count", "2", "--json", "--json"],
        &["tasting", "generate", "--count", "2", "--page", "2"],
        &["tasting", "generate", "--count", "2", "--status", "sealed"],
        &["tasting", "generate", "--count", "2", "--include-archived"],
        &["tasting", "generate", "--count", "2", "--search", ""],
        &["tasting", "generate", "--count", "2", "--type", "  "],
        &["tasting", "generate", "--count", "2", "--location", "\t"],
        &["tasting", "generate", "--count", "2", "--tag", " "],
    ] {
        failure(root, &run(root, &live, args), 2);
        assert!(!live.exists(), "storage created for {args:?}");
    }
    for flag in ["--search", "--type", "--location", "--tag"] {
        let overlong = format!(
            "private-{}",
            "x".repeat(if flag == "--tag" { 64 } else { 512 })
        );
        let args = ["tasting", "generate", "--count", "2", flag, &overlong];
        failure(root, &run(root, &live, &args), 2);
        assert!(!live.exists());
    }
    let a = run(
        root,
        &live,
        &["tasting", "generate", "--count", "private-first"],
    );
    let b = run(
        root,
        &live,
        &["tasting", "generate", "--count", "private-second"],
    );
    failure(root, &a, 2);
    failure(root, &b, 2);
    assert_eq!(a.stderr, b.stderr);
}

#[tokio::test]
async fn insufficient_matches_are_usage_errors_without_disclosing_filters() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let pool = storage::open(root).await.unwrap();
    for json in [false, true] {
        let mut args = vec![
            "tasting",
            "generate",
            "--count",
            "2",
            "--search",
            "private-search",
            "--type",
            "private-type",
            "--location",
            "private-location",
            "--tag",
            "private-tag",
        ];
        if json {
            args.push("--json");
        }
        failure(root, &run(root, root, &args), 2);
    }
    pool.close().await;
}

#[tokio::test]
async fn absent_invalid_legacy_and_newer_stores_are_not_created_or_upgraded() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    let variants: &[&[&str]] = &[
        &["tasting", "generate", "--count", "2"],
        &["tasting", "generate", "--count", "2", "--json"],
    ];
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
        let other = root.join("private-other-missing");
        let a = run(root, &live, args);
        let b = run(root, &other, args);
        failure(root, &a, 1);
        failure(root, &b, 1);
        assert_eq!(a.stderr, b.stderr);
    }
}

#[tokio::test]
async fn refuses_newer_schema_in_active_wal_without_checkpointing() {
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
        &["tasting", "generate", "--count", "2"][..],
        &["tasting", "generate", "--count", "2", "--json"],
    ] {
        failure(root, &run(root, root, args), 1);
        assert_eq!(fs::read(&db).unwrap(), before);
        assert_eq!(fs::read(&wal).unwrap(), wal_before);
    }
    pool.close().await;
}

#[tokio::test]
async fn valid_draw_preserves_active_database_and_wal_in_both_modes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let pool = storage::open(root).await.unwrap();
    sqlx::raw_sql(ELIGIBLE).execute(&pool).await.unwrap();
    let db = root.join(DB);
    let wal = root.join(format!("{DB}-wal"));
    let db_before = fs::read(&db).unwrap();
    let wal_before = fs::read(&wal).unwrap();
    assert!(!wal_before.is_empty());
    for args in [
        &["tasting", "generate", "--count", "2"][..],
        &["tasting", "generate", "--count", "2", "--json"],
    ] {
        let out = run(root, root, args);
        assert!(out.status.success(), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        assert!(!out.stdout.is_empty());
        assert_eq!(fs::read(&db).unwrap(), db_before);
        assert_eq!(fs::read(&wal).unwrap(), wal_before);
    }
    pool.close().await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn failed_stdout_after_valid_draw_is_an_operation_error() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let pool = storage::open(root).await.unwrap();
    sqlx::raw_sql(ELIGIBLE).execute(&pool).await.unwrap();
    for args in [
        &["tasting", "generate", "--count", "2"][..],
        &["tasting", "generate", "--count", "2", "--json"],
    ] {
        // Prove the fixture can draw before testing the output failure.
        assert!(run(root, root, args).status.success());
        let full = File::options().write(true).open("/dev/full").unwrap();
        let out = command(root, root, args)
            .stdout(Stdio::from(full))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        failure(root, &out, 1);
    }
    pool.close().await;
}
