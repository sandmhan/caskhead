//! F16/F17: restore to a new directory fails closed at the real CLI boundary.
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
#[cfg(target_os = "linux")]
use std::{fs::File, process::Stdio};

use caskhead::storage;
use tempfile::tempdir;

const DB: &str = "caskhead.sqlite3";

#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Directory,
    File(Vec<u8>),
    Symlink(PathBuf),
}

// Capture names and bytes, including hidden staging directories and dangling links.
fn tree(root: &Path) -> BTreeMap<PathBuf, Entry> {
    fn visit(root: &Path, dir: &Path, entries: &mut BTreeMap<PathBuf, Entry>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            let value = if kind.is_symlink() {
                Entry::Symlink(fs::read_link(&path).unwrap())
            } else if kind.is_dir() {
                Entry::Directory
            } else {
                assert!(kind.is_file());
                Entry::File(fs::read(&path).unwrap())
            };
            entries.insert(path.strip_prefix(root).unwrap().to_owned(), value);
            if kind.is_dir() {
                visit(root, &path, entries);
            }
        }
    }
    let mut entries = BTreeMap::new();
    visit(root, root, &mut entries);
    entries
}

fn command(root: &Path, input: &Path, destination: &Path, json: bool) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    cmd.current_dir(root)
        .env("TMPDIR", root.join("private-scratch"))
        .env("CASKHEAD_DATA_DIR", root.join("private-live"))
        .arg("restore")
        .arg(input)
        .arg("--to-new")
        .arg(destination)
        .arg("--yes");
    if json {
        cmd.arg("--json");
    }
    cmd
}

fn redacted(root: &Path, out: &Output) {
    for stream in [&out.stdout, &out.stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(
            !text.contains(root.to_str().unwrap()),
            "path disclosed: {text}"
        );
        assert!(!text.contains("private-"), "private data disclosed: {text}");
    }
}

fn failure(root: &Path, out: &Output, code: i32) {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(!out.stderr.is_empty(), "{out:?}");
    redacted(root, out);
}

async fn fixture(root: &Path) -> PathBuf {
    fs::create_dir(root.join("private-scratch")).unwrap();
    let source = root.join("private-source");
    let pool = storage::open(&source).await.unwrap();
    sqlx::query("INSERT INTO release(id, name) VALUES(zeroblob(16), 'private-synthetic-release')")
        .execute(&pool)
        .await
        .unwrap();
    let archive = root.join("private-backup.zip");
    storage::backup_zip(&pool, &archive).await.unwrap();
    pool.close().await;
    archive
}

async fn assert_complete(destination: &Path) {
    assert!(destination.join(DB).is_file());
    let pool = storage::open_current_read_only(destination).await.unwrap();
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM release WHERE id = zeroblob(16) AND name = 'private-synthetic-release'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
    pool.close().await;
}

#[tokio::test]
async fn corrupt_missing_and_existing_destinations_leave_everything_unchanged() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let archive = fixture(root).await;
    let corrupt = root.join("private-corrupt.zip");
    let bytes = fs::read(&archive).unwrap();
    fs::write(&corrupt, &bytes[..bytes.len() / 2]).unwrap();
    let existing_dir = root.join("private-existing-dir");
    fs::create_dir(&existing_dir).unwrap();
    fs::write(
        existing_dir.join("private-sentinel"),
        b"keep directory contents",
    )
    .unwrap();
    let existing_file = root.join("private-existing-file");
    fs::write(&existing_file, b"keep file contents").unwrap();
    let missing_input = root.join("private-missing-input.zip");
    let missing_parent = root.join("private-missing-parent/private-destination");
    let destination = root.join("private-destination");
    let before = tree(root);
    for json in [false, true] {
        for (input, target, code) in [
            (&corrupt, &destination, 2),
            (&missing_input, &destination, 1),
            (&archive, &existing_dir, 1),
            (&archive, &existing_file, 1),
            (&archive, &missing_parent, 1),
        ] {
            let out = command(root, input, target, json).output().unwrap();
            failure(root, &out, code);
            assert_eq!(
                tree(root),
                before,
                "failure must not change files or leave staging debris"
            );
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn existing_and_dangling_destination_symlinks_are_never_followed() {
    use std::os::unix::fs::symlink;
    let dir = tempdir().unwrap();
    let root = dir.path();
    let archive = fixture(root).await;
    let target = root.join("private-target");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("private-sentinel"), b"keep target bytes").unwrap();
    let link = root.join("private-link");
    let dangling = root.join("private-dangling");
    symlink(&target, &link).unwrap();
    symlink(root.join("private-absent"), &dangling).unwrap();
    let before = tree(root);
    for json in [false, true] {
        for destination in [&link, &dangling] {
            let out = command(root, &archive, destination, json).output().unwrap();
            failure(root, &out, 1);
            assert_eq!(
                tree(root),
                before,
                "symlink, target and all other bytes must survive"
            );
        }
    }
}

#[tokio::test]
async fn successful_restore_publishes_a_complete_collection_without_debris() {
    for json in [false, true] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let archive = fixture(root).await;
        let before = tree(root);
        let destination = root.join("private-destination");
        let out = command(root, &archive, &destination, json)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        assert!(!out.stdout.is_empty());
        if json {
            let _: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        }
        redacted(root, &out);
        let mut after = tree(root);
        after.retain(|path, _| !path.starts_with("private-destination"));
        assert_eq!(after, before, "source changed or staging debris remains");
        assert_complete(&destination).await;
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn lost_report_warns_that_restore_completed_and_returns_failure() {
    for json in [false, true] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let archive = fixture(root).await;
        let before = tree(root);
        let destination = root.join("private-destination");
        let full = File::options().write(true).open("/dev/full").unwrap();
        let out = command(root, &archive, &destination, json)
            .stdout(Stdio::from(full))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr)
                .to_lowercase()
                .contains("restored"),
            "{out:?}"
        );
        redacted(root, &out);
        let mut after = tree(root);
        after.retain(|path, _| !path.starts_with("private-destination"));
        assert_eq!(after, before, "source changed or staging debris remains");
        assert_complete(&destination).await;
    }
}
