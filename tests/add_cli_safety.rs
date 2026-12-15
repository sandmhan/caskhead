//! F01/F04/F17 (#7/#17): collection add safety at the real binary boundary.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use caskhead::storage;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

const DB: &str = "caskhead.sqlite3";

fn command(root: &Path, live: &Path, args: &[&str], json: bool) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    cmd.current_dir(root)
        .env("CASKHEAD_DATA_DIR", live)
        .env("TMPDIR", root)
        .args(["collection", "add"])
        .args(args);
    if json {
        cmd.arg("--json");
    }
    cmd
}

fn redacted(root: &Path, out: &Output) {
    for bytes in [&out.stdout, &out.stderr] {
        let text = String::from_utf8_lossy(bytes);
        assert!(
            !text.contains(root.to_str().unwrap()),
            "path disclosed: {text}"
        );
        for value in ["private-", "11111111-1111-4111-8111-111111111111"] {
            assert!(!text.contains(value), "private value disclosed: {text}");
        }
    }
}

fn rejected(root: &Path, out: &Output, code: i32) {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(!out.stderr.is_empty(), "{out:?}");
    redacted(root, out);
}

#[test]
fn invalid_arguments_and_missing_confirmation_fail_before_database_access() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    let cases: &[&[&str]] = &[
        &["--name", "private-name", "--capacity-ml", "750"],
        &["--capacity-ml", "750", "--yes"],
        &[
            "--name",
            "private-name",
            "--release-id",
            "11111111-1111-4111-8111-111111111111",
            "--release-revision",
            "1",
            "--capacity-ml",
            "750",
            "--yes",
        ],
        &[
            "--release-id",
            "11111111-1111-4111-8111-111111111111",
            "--capacity-ml",
            "750",
            "--yes",
        ],
        &["--release-revision", "1", "--capacity-ml", "750", "--yes"],
        &[
            "--release-id",
            "11111111-1111-4111-8111-111111111111",
            "--release-revision",
            "1",
            "--brand",
            "private-brand",
            "--capacity-ml",
            "750",
            "--yes",
        ],
        &["--name", "private-name", "--capacity-ml", "0", "--yes"],
        &[
            "--name",
            "private-name",
            "--capacity-ml",
            "private-capacity",
            "--yes",
        ],
        &[
            "--release-id",
            "private-invalid-uuid",
            "--release-revision",
            "1",
            "--capacity-ml",
            "750",
            "--yes",
        ],
        &[
            "--release-id",
            "11111111-1111-4111-8111-111111111111",
            "--release-revision",
            "private-revision",
            "--capacity-ml",
            "750",
            "--yes",
        ],
        &[
            "--name",
            "private-name",
            "--capacity-ml",
            "750",
            "--purchase-date",
            "private-date",
            "--yes",
        ],
        &[
            "--name",
            "private-name",
            "--capacity-ml",
            "750",
            "--cost-minor",
            "123",
            "--yes",
        ],
        &[
            "--name",
            "private-name",
            "--capacity-ml",
            "750",
            "--currency",
            "USD",
            "--yes",
        ],
        &[
            "--name",
            "private-name",
            "--capacity-ml",
            "750",
            "--cost-minor",
            "private-cost",
            "--currency",
            "USD",
            "--yes",
        ],
        &[
            "--name",
            "private-name",
            "--capacity-ml",
            "750",
            "--cost-minor",
            "123",
            "--currency",
            "private-currency",
            "--yes",
        ],
    ];
    for json in [false, true] {
        for args in cases {
            let out = command(root, &live, args, json).output().unwrap();
            rejected(root, &out, 2);
            assert!(!live.exists(), "created data directory for {args:?}");
        }
    }
}

#[tokio::test]
async fn absent_invalid_and_old_database_are_not_created_or_migrated() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    let args = ["--name", "private-name", "--capacity-ml", "750", "--yes"];
    for json in [false, true] {
        rejected(
            root,
            &command(root, &live, &args, json).output().unwrap(),
            1,
        );
        assert!(!live.exists());
    }
    fs::create_dir(&live).unwrap();
    for json in [false, true] {
        rejected(
            root,
            &command(root, &live, &args, json).output().unwrap(),
            1,
        );
        assert_eq!(fs::read_dir(&live).unwrap().count(), 0);
    }
    let db = live.join(DB);
    fs::write(&db, b"private-invalid-database").unwrap();
    for json in [false, true] {
        rejected(
            root,
            &command(root, &live, &args, json).output().unwrap(),
            1,
        );
        assert_eq!(fs::read(&db).unwrap(), b"private-invalid-database");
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
        rejected(
            root,
            &command(root, &live, &args, json).output().unwrap(),
            1,
        );
        assert_eq!(fs::read(&db).unwrap(), before);
        assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
    }
}

#[tokio::test]
async fn newer_schema_in_active_wal_is_not_migrated_or_modified() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    let pool = storage::open(&live).await.unwrap();
    let db = live.join(DB);
    let wal = live.join(format!("{DB}-wal"));
    sqlx::query("PRAGMA user_version = 2147483647")
        .execute(&pool)
        .await
        .unwrap();
    let before = fs::read(&db).unwrap();
    let wal_before = fs::read(&wal).unwrap();
    let args = ["--name", "private-name", "--capacity-ml", "750", "--yes"];
    for json in [false, true] {
        rejected(
            root,
            &command(root, &live, &args, json).output().unwrap(),
            1,
        );
        assert_eq!(fs::read(&db).unwrap(), before);
        assert_eq!(fs::read(&wal).unwrap(), wal_before);
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(version, 2147483647);
    }
    pool.close().await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn failed_stdout_warns_of_commit_and_new_release_and_bottle_persist() {
    use std::process::Stdio;
    for json in [false, true] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let live = root.join("private-live");
        storage::open(&live).await.unwrap().close().await;
        let args = [
            "--name",
            "private-name",
            "--brand",
            "private-brand",
            "--capacity-ml",
            "750",
            "--location",
            "private-location",
            "--purchase-date",
            "2024-02-29",
            "--cost-minor",
            "1234",
            "--currency",
            "USD",
            "--yes",
        ];
        let full = fs::File::options().write(true).open("/dev/full").unwrap();
        let out = command(root, &live, &args, json)
            .stdout(Stdio::from(full))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("committed"),
            "{out:?}"
        );
        redacted(root, &out);
        let pool = storage::open_current_read_only(&live).await.unwrap();
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM bottle b JOIN release r ON r.id = b.release_id \
             WHERE r.name = 'private-name' AND r.brand = 'private-brand' \
             AND b.capacity_ml = 750 AND b.remaining_ml = 750 AND b.status = 'sealed' \
             AND b.location = 'private-location' AND b.purchase_date = '2024-02-29' \
             AND b.cost_minor = 1234 AND b.currency = 'USD' AND b.archive_at IS NULL \
             AND r.archive_at IS NULL AND b.revision = 1 AND r.revision = 1",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(count, 1);
        let releases: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
            .fetch_one(&pool)
            .await
            .unwrap();
        let bottles: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((releases, bottles), (1, 1));
        pool.close().await;
    }
}
