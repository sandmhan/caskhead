//! F15/F17: confirmed JSON import must fail safely at the real CLI boundary.
use std::{
    fs::{self, File},
    path::Path,
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

use caskhead::{
    application::{create_bottle, create_release, export_json},
    domain::{Acquisition, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId},
    storage,
};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

const DB: &str = "caskhead.sqlite3";
const INPUT: &str = "private-input.json";
const LIMIT: u64 = 64 * 1024 * 1024;

fn command(root: &Path, live: &Path, input: &str, json: bool) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    cmd.current_dir(root)
        .env("CASKHEAD_DATA_DIR", live)
        .env("TMPDIR", root)
        .args(["import", input, "--format", "json", "--yes"]);
    if json {
        cmd.arg("--json");
    }
    cmd
}

fn run(root: &Path, live: &Path, input: &str, json: bool) -> Output {
    // Bound the FIFO case as well as ordinary invocations: a blocking open must
    // fail the test rather than hanging the entire suite indefinitely.
    let mut child = command(root, live, input, json)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if child.try_wait().unwrap().is_some() {
            return child.wait_with_output().unwrap();
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("import blocked on input {input}");
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn failure(root: &Path, out: &Output, code: i32) {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(!out.stderr.is_empty());
    redacted(root, out);
}

fn redacted(root: &Path, out: &Output) {
    for bytes in [&out.stdout, &out.stderr] {
        let text = String::from_utf8_lossy(bytes);
        assert!(
            !text.contains(root.to_str().unwrap()),
            "path leaked: {text}"
        );
        for secret in ["private-", "00000000-0000-0000-0000-00000000000"] {
            assert!(!text.contains(secret), "private data leaked: {text}");
        }
    }
}

async fn fixture(root: &Path) -> Vec<u8> {
    let source = root.join("private-source");
    let pool = storage::open(&source).await.unwrap();
    let release = ReleaseId(2u128.to_be_bytes());
    create_release(
        &pool,
        release,
        &ReleaseDetails {
            name: "private-release".into(),
            notes: Some("private-note".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    create_bottle(
        &pool,
        BottleId(1u128.to_be_bytes()),
        release,
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap(),
        Acquisition {
            location: Some("private-shelf".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut bytes = Vec::new();
    export_json(&pool, &mut bytes).await.unwrap();
    pool.close().await;
    fs::write(root.join(INPUT), &bytes).unwrap();
    bytes
}

#[tokio::test]
async fn absent_invalid_and_legacy_destination_are_not_created_or_migrated() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let original = fixture(root).await;
    let live = root.join("private-live");
    for json in [false, true] {
        failure(root, &run(root, &live, INPUT, json), 1);
        assert!(!live.exists());
    }
    fs::create_dir(&live).unwrap();
    for json in [false, true] {
        failure(root, &run(root, &live, INPUT, json), 1);
        assert_eq!(fs::read_dir(&live).unwrap().count(), 0);
    }
    let database = live.join(DB);
    fs::write(&database, b"private-invalid-database").unwrap();
    for json in [false, true] {
        failure(root, &run(root, &live, INPUT, json), 1);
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
    for json in [false, true] {
        failure(root, &run(root, &live, INPUT, json), 1);
        assert_eq!(fs::read(&database).unwrap(), before);
        assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
    }
    assert_eq!(fs::read(root.join(INPUT)).unwrap(), original);
}

#[cfg(unix)]
#[tokio::test]
async fn unsafe_or_missing_input_is_rejected_without_changing_the_collection() {
    use std::os::unix::fs::symlink;
    let dir = tempdir().unwrap();
    let root = dir.path();
    let original = fixture(root).await;
    let live = root.join("private-live");
    storage::open(&live).await.unwrap().close().await;
    let before = fs::read(live.join(DB)).unwrap();
    symlink(root.join(INPUT), root.join("private-link.json")).unwrap();
    symlink(
        root.join("private-missing.json"),
        root.join("private-dangling.json"),
    )
    .unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(root.join("private-fifo.json"))
            .status()
            .unwrap()
            .success()
    );
    File::create(root.join("private-large.json"))
        .unwrap()
        .set_len(LIMIT + 1)
        .unwrap();
    for json in [false, true] {
        for (name, code) in [
            ("private-missing.json", 1),
            ("private-link.json", 1),
            ("private-dangling.json", 1),
            ("private-fifo.json", 1),
            ("private-large.json", 2),
        ] {
            failure(root, &run(root, &live, name, json), code);
            assert_eq!(
                fs::read(live.join(DB)).unwrap(),
                before,
                "changed after {name}"
            );
        }
        // Two distinct missing private paths must produce the same fixed diagnostic.
        let a = run(root, &live, "private-missing.json", json);
        let b = run(root, &live, "private-another-missing.json", json);
        failure(root, &a, 1);
        failure(root, &b, 1);
        assert_eq!(a.stderr, b.stderr);
    }
    assert_eq!(fs::read(root.join(INPUT)).unwrap(), original);
    assert_eq!(
        fs::metadata(root.join("private-large.json")).unwrap().len(),
        LIMIT + 1
    );
    assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn lost_report_returns_failure_and_warns_after_the_records_are_committed() {
    for json in [false, true] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let original = fixture(root).await;
        let live = root.join("private-live");
        storage::open(&live).await.unwrap().close().await;
        let full = File::options().write(true).open("/dev/full").unwrap();
        let out = command(root, &live, INPUT, json)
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
        assert_eq!(fs::read(root.join(INPUT)).unwrap(), original);
        let pool = storage::open_current_read_only(&live).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle b JOIN release r ON r.id = b.release_id WHERE b.id = ? AND r.id = ? AND r.name = 'private-release' AND r.notes = 'private-note' AND b.location = 'private-shelf'")
            .bind(1u128.to_be_bytes().to_vec()).bind(2u128.to_be_bytes().to_vec())
            .fetch_one(&pool).await.unwrap();
        assert_eq!(count, 1);
        pool.close().await;
    }
}
