//! F09/F17: wishlist list refuses unsafe inputs and never writes the store.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use caskhead::{
    application::add_wish,
    domain::{WishId, WishPriority, WishTarget, WishlistDraft},
    storage,
};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

const DB: &str = "caskhead.sqlite3";
const ABSENT: &str = "11111111-1111-4111-8111-111111111111";
const OTHER_ABSENT: &str = "22222222-2222-4222-8222-222222222222";

fn command(root: &Path, live: &Path, args: &[&str], json: bool) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    cmd.current_dir(root)
        .env("CASKHEAD_DATA_DIR", live)
        .env("TMPDIR", root)
        .args(["wishlist", "list"])
        .args(args);
    if json {
        cmd.arg("--json");
    }
    cmd
}

fn run(root: &Path, live: &Path, args: &[&str], json: bool) -> Output {
    command(root, live, args, json).output().unwrap()
}

fn rejected(root: &Path, out: &Output, code: i32) {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(!out.stderr.is_empty(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stderr);
    for secret in [root.to_str().unwrap(), "private-", ABSENT, OTHER_ABSENT] {
        assert!(!text.contains(secret), "diagnostic leaked input: {text}");
    }
}

#[test]
fn wishlist_help_is_discoverable_without_opening_storage() {
    let dir = tempdir().unwrap();
    let live = dir.path().join("private-missing-store");
    for (args, expected) in [
        (&["--help"][..], &["wishlist"][..]),
        (&["wishlist", "--help"][..], &["list"][..]),
        (
            &["wishlist", "list", "--help"][..],
            &["--before", "--json"][..],
        ),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_caskhead"))
            .env("CASKHEAD_DATA_DIR", &live)
            .args(args)
            .output()
            .unwrap();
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
fn bad_flags_and_malformed_cursor_fail_before_access_with_fixed_errors() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-missing-store");
    let cases: &[&[&str]] = &[
        &["--before"],
        &["--before", "private-invalid"],
        &["--before", "11111111-1111-4111-8111-11111111111z"],
        &["--unknown-private-flag"],
        &["private-positional"],
        &["--json", "--json"],
        &["--before", ABSENT, "--before", OTHER_ABSENT],
    ];
    for json in [false, true] {
        for args in cases {
            let out = run(root, &live, args, json);
            rejected(root, &out, 2);
            assert!(!live.exists(), "storage accessed for {args:?}");
        }
        let first = run(root, &live, &["--before", "private-first"], json);
        let second = run(root, &live, &["--before", "private-second"], json);
        assert_eq!(first.stderr, second.stderr);
    }
}

#[tokio::test]
async fn absent_invalid_and_old_storage_are_not_created_or_migrated() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    for json in [false, true] {
        rejected(root, &run(root, &live, &[], json), 1);
        assert!(!live.exists());
    }
    fs::create_dir(&live).unwrap();
    for json in [false, true] {
        rejected(root, &run(root, &live, &[], json), 1);
        assert_eq!(fs::read_dir(&live).unwrap().count(), 0);
    }
    let db = live.join(DB);
    let invalid = b"private-invalid-database";
    fs::write(&db, invalid).unwrap();
    for json in [false, true] {
        rejected(root, &run(root, &live, &[], json), 1);
        assert_eq!(fs::read(&db).unwrap(), invalid);
        assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
    }
    fs::remove_file(&db).unwrap();
    let mut conn = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&db)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    sqlx::raw_sql(include_str!("../fixtures/storage-v1.sql"))
        .execute(&mut conn)
        .await
        .unwrap();
    conn.close().await.unwrap();
    let before = fs::read(&db).unwrap();
    assert_eq!(&before[60..64], &1u32.to_be_bytes());
    for json in [false, true] {
        rejected(root, &run(root, &live, &[], json), 1);
        assert_eq!(fs::read(&db).unwrap(), before);
        assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
    }
}

#[tokio::test]
async fn absent_cursor_is_usage_error_without_disclosing_cursor() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    let pool = storage::open(&live).await.unwrap();
    for json in [false, true] {
        let first = run(root, &live, &["--before", ABSENT], json);
        let second = run(root, &live, &["--before", OTHER_ABSENT], json);
        rejected(root, &first, 2);
        rejected(root, &second, 2);
        assert_eq!(first.stderr, second.stderr);
    }
    pool.close().await;
}

#[tokio::test]
async fn active_wal_read_and_newer_version_refusal_leave_database_and_wal_unchanged() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    let pool = storage::open(&live).await.unwrap();
    add_wish(
        &pool,
        WishId([42; 16]),
        WishlistDraft {
            target: WishTarget::DraftName("private-wish".into()),
            priority: WishPriority::Normal,
            target_price: None,
            rarity: None,
            date: None,
            notes: None,
            links: vec![],
        },
    )
    .await
    .unwrap();
    let db = live.join(DB);
    let wal = live.join(format!("{DB}-wal"));
    let before = fs::read(&db).unwrap();
    let wal_before = fs::read(&wal).unwrap();
    for json in [false, true] {
        let out = run(root, &live, &[], json);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("private-wish"));
        assert_eq!(fs::read(&db).unwrap(), before);
        assert_eq!(fs::read(&wal).unwrap(), wal_before);
    }
    sqlx::query("PRAGMA user_version = 2147483647")
        .execute(&pool)
        .await
        .unwrap();
    let before = fs::read(&db).unwrap();
    let wal_before = fs::read(&wal).unwrap();
    for json in [false, true] {
        rejected(root, &run(root, &live, &[], json), 1);
        assert_eq!(fs::read(&db).unwrap(), before);
        assert_eq!(fs::read(&wal).unwrap(), wal_before);
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(version, 2147483647);
    }
    // SQLite may update its shared-memory coordination file while reading.
    pool.close().await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn failed_stdout_is_a_redacted_operation_failure_in_both_modes() {
    use std::{fs::File, process::Stdio};
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    storage::open(&live).await.unwrap().close().await;
    for json in [false, true] {
        let full = File::options().write(true).open("/dev/full").unwrap();
        let out = command(root, &live, &[], json)
            .stdout(Stdio::from(full))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        rejected(root, &out, 1);
    }
}
