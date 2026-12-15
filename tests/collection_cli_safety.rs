//! F02/F17: collection browsing fails closed at the actual CLI boundary.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

#[cfg(target_os = "linux")]
use caskhead::storage;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
#[cfg(target_os = "linux")]
use std::{fs::File, process::Stdio};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";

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

fn failure(root: &Path, output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(!output.stderr.is_empty(), "{output:?}");
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(!diagnostic.contains("private-"), "{diagnostic}");
    assert!(!diagnostic.contains(root.to_str().unwrap()), "{diagnostic}");
}

#[test]
fn invalid_arguments_are_usage_errors_before_storage_access_and_are_redacted() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-missing-store");
    let oversized_tag = format!("private-{}", "x".repeat(65));
    let oversized_filter = format!("private-{}", "x".repeat(513));
    let oversized_search = format!("private-{}", "x".repeat(513));
    for args in [
        vec!["collection", "search"],
        vec!["collection", "search", ""],
        vec!["collection", "search", "   "],
        vec!["collection", "search", &oversized_search],
        vec!["collection", "list", "--page", "0"],
        vec!["collection", "list", "--page-size", "0"],
        vec!["collection", "list", "--page-size", "101"],
        vec!["collection", "search", "whiskey", "--page", "0"],
        vec!["collection", "search", "whiskey", "--page-size", "101"],
        vec!["collection", "list", "--tag", " "],
        vec!["collection", "list", "--tag", &oversized_tag],
        vec!["collection", "list", "--type", " "],
        vec!["collection", "list", "--type", &oversized_filter],
        vec!["collection", "list", "--location", " "],
        vec!["collection", "list", "--location", &oversized_filter],
        vec!["collection", "list", "--status", "private-invalid"],
        vec!["collection", "list", "--sort", "private-invalid"],
        vec!["collection", "list", "--page", "private-invalid"],
        vec!["collection", "list", "--page-size", "private-invalid"],
        vec!["collection", "private-invalid"],
    ] {
        for json in [false, true] {
            let mut invocation = args.clone();
            if json {
                invocation.push("--json");
            }
            let out = run(root, &live, &invocation);
            failure(root, &out, 2);
            assert!(!live.exists(), "storage created for {invocation:?}");
        }
    }
    // The same kind of malformed value must not affect its fixed diagnostic.
    for option in ["--sort", "--status", "--page", "--page-size"] {
        let a = run(
            root,
            &live,
            &["collection", "list", option, "private-first"],
        );
        let b = run(
            root,
            &live,
            &["collection", "list", option, "private-second"],
        );
        failure(root, &a, 2);
        failure(root, &b, 2);
        assert_eq!(a.stderr, b.stderr, "diagnostic varies for {option}");
    }
}

#[tokio::test]
async fn missing_invalid_and_old_storage_are_not_created_or_migrated() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    let variants: &[&[&str]] = &[
        &["collection", "list"],
        &["collection", "list", "--json"],
        &["collection", "search", "private-search"],
        &["collection", "search", "private-search", "--json"],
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
    let database = live.join(DATABASE);
    let invalid = b"private-invalid-database";
    fs::write(&database, invalid).unwrap();
    for args in variants {
        failure(root, &run(root, &live, args), 1);
        assert_eq!(fs::read(&database).unwrap(), invalid);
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
    // Storage errors must not disclose the selected path or search value.
    let a = run(root, &live, &["collection", "search", "private-first"]);
    let b = run(root, &live, &["collection", "search", "private-second"]);
    failure(root, &a, 1);
    failure(root, &b, 1);
    assert_eq!(a.stderr, b.stderr);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn failed_stdout_is_an_operation_failure_for_list_and_search() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let live = root.join("private-live");
    storage::open(&live).await.unwrap().close().await;
    for args in [
        &["collection", "list"][..],
        &["collection", "list", "--json"],
        &["collection", "search", "private-search"],
        &["collection", "search", "private-search", "--json"],
    ] {
        let full = File::options().write(true).open("/dev/full").unwrap();
        let out = command(root, &live, args)
            .stdout(Stdio::from(full))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        failure(root, &out, 1);
    }
}
