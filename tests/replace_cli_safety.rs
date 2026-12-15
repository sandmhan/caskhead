//! F16/F17: refused stopped-collection replacement is non-destructive at the CLI boundary.
#![cfg(unix)]

use std::{
    collections::BTreeMap,
    fs::{self, File, TryLockError},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output},
    time::Duration,
};

use caskhead::storage;
use tempfile::{Builder, TempDir};
use tokio::time::{sleep, timeout};

const ARCHIVE: &str = "private-backup.zip";
const LIVE: &str = "private-live";
const PREVIOUS: &str = "private-previous";
const IGNORED: &str = "private-configured-but-absent";

#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Directory(u32),
    File(u32, Vec<u8>),
    Symlink(PathBuf),
}

// Include hidden staging files, modes and dangling links, without following links.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Entry> {
    fn visit(root: &Path, dir: &Path, result: &mut BTreeMap<PathBuf, Entry>) {
        for item in fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            let mode = metadata.permissions().mode() & 0o777;
            let kind = metadata.file_type();
            let entry = if kind.is_symlink() {
                Entry::Symlink(fs::read_link(&path).unwrap())
            } else if kind.is_dir() {
                Entry::Directory(mode)
            } else {
                assert!(kind.is_file());
                Entry::File(mode, fs::read(&path).unwrap())
            };
            result.insert(path.strip_prefix(root).unwrap().to_owned(), entry);
            if kind.is_dir() {
                visit(root, &path, result);
            }
        }
    }
    let mut result = BTreeMap::new();
    visit(root, root, &mut result);
    result
}

async fn fixture() -> TempDir {
    let dir = Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap();
    let root = dir.path();
    fs::create_dir(root.join("private-scratch")).unwrap();
    let pool = storage::open(&root.join(LIVE)).await.unwrap();
    sqlx::query("INSERT INTO release(id, name) VALUES(zeroblob(16), 'private-synthetic-release')")
        .execute(&pool)
        .await
        .unwrap();
    storage::backup_zip(&pool, &root.join(ARCHIVE))
        .await
        .unwrap();
    pool.close().await;
    drop(pool);
    // Let SQLx finish releasing the fixture's shared lease before running a
    // child that must reach validation rather than fail on lock contention.
    let directory = File::open(root.join(LIVE)).unwrap();
    timeout(Duration::from_secs(5), async {
        loop {
            match directory.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => sleep(Duration::from_millis(10)).await,
                Err(error) => panic!("failed to probe fixture directory lease: {error}"),
            }
        }
    })
    .await
    .expect("fixture directory lease still held after closing the pool");
    drop(directory);
    dir
}

fn run(root: &Path, archive: &str, flags: &[&str], json: bool) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    cmd.current_dir(root)
        .env("TMPDIR", root.join("private-scratch"))
        .env("CASKHEAD_DATA_DIR", root.join(IGNORED))
        .arg("restore")
        .arg(archive)
        .args(flags);
    if json {
        cmd.arg("--json");
    }
    cmd.output().unwrap()
}

fn rejected(root: &Path, out: &Output, code: i32) {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(!out.stderr.is_empty(), "{out:?}");
    let diagnostic = String::from_utf8_lossy(&out.stderr);
    assert!(!diagnostic.contains(root.to_str().unwrap()), "{out:?}");
    assert!(!diagnostic.contains("private-"), "{out:?}");
    assert!(
        !root.join(IGNORED).exists(),
        "must not initialize configured data directory"
    );
}

#[tokio::test]
async fn invalid_replace_flags_fail_before_any_filesystem_change() {
    let dir = fixture().await;
    let root = dir.path();
    let before = snapshot(root);
    let cases: &[&[&str]] = &[
        &["--replace", LIVE],
        &["--replace", LIVE, "--yes"],
        &["--replace", LIVE, "--keep-original", PREVIOUS],
        &["--keep-original", PREVIOUS, "--yes"],
        &["--keep-original", PREVIOUS],
        &["--replace"],
        &["--replace", LIVE, "--keep-original"],
        &["--replace=", "--keep-original", PREVIOUS, "--yes"],
        &["--replace", LIVE, "--keep-original=", "--yes"],
        &[
            "--replace",
            LIVE,
            "--keep-original",
            PREVIOUS,
            "--yes",
            "--preview",
        ],
        &[
            "--replace",
            LIVE,
            "--keep-original",
            PREVIOUS,
            "--yes",
            "--to-new",
            "private-new",
        ],
        &[
            "--replace",
            LIVE,
            "--keep-original",
            PREVIOUS,
            "--yes",
            "--replace",
            LIVE,
        ],
        &[
            "--replace",
            LIVE,
            "--keep-original",
            PREVIOUS,
            "--yes",
            "--keep-original",
            PREVIOUS,
        ],
        &[
            "--replace",
            LIVE,
            "--keep-original",
            PREVIOUS,
            "--yes",
            "private-extra",
        ],
    ];
    for json in [false, true] {
        for flags in cases {
            let out = run(root, ARCHIVE, flags, json);
            rejected(root, &out, 2);
            assert_eq!(snapshot(root), before, "changed files for {flags:?}");
        }
    }
}

#[tokio::test]
async fn invalid_zip_leaves_live_and_previous_untouched() {
    let dir = fixture().await;
    let root = dir.path();
    let mut bytes = fs::read(root.join(ARCHIVE)).unwrap();
    bytes.truncate(bytes.len() / 2);
    fs::write(root.join("private-invalid.zip"), bytes).unwrap();
    let before = snapshot(root);
    for json in [false, true] {
        let out = run(
            root,
            "private-invalid.zip",
            &["--replace", LIVE, "--keep-original", PREVIOUS, "--yes"],
            json,
        );
        rejected(root, &out, 2);
        assert_eq!(snapshot(root), before);
    }
}

#[tokio::test]
async fn occupied_previous_and_missing_live_fail_without_initializing_or_overwriting() {
    let dir = fixture().await;
    let root = dir.path();
    fs::write(root.join("private-occupied-file"), b"private sentinel").unwrap();
    fs::create_dir(root.join("private-occupied-dir")).unwrap();
    fs::write(root.join("private-occupied-dir/private-sentinel"), b"keep").unwrap();
    symlink("private-absent-target", root.join("private-dangling")).unwrap();
    let before = snapshot(root);
    for json in [false, true] {
        for (live, previous) in [
            (LIVE, "private-occupied-file"),
            (LIVE, "private-occupied-dir"),
            (LIVE, "private-dangling"),
            ("private-missing-live", PREVIOUS),
        ] {
            let out = run(
                root,
                ARCHIVE,
                &["--replace", live, "--keep-original", previous, "--yes"],
                json,
            );
            rejected(root, &out, 1);
            assert_eq!(
                snapshot(root),
                before,
                "changed files for {live}, {previous}"
            );
        }
    }
}

#[tokio::test]
async fn pending_recovery_sidecars_are_preserved_and_replacement_is_refused() {
    let dir = fixture().await;
    let root = dir.path();
    for name in ["caskhead.sqlite3-wal", "caskhead.sqlite3-journal"] {
        let sidecar = root.join(LIVE).join(name);
        fs::write(&sidecar, b"synthetic pending recovery data").unwrap();
        let before = snapshot(root);
        for json in [false, true] {
            let out = run(
                root,
                ARCHIVE,
                &["--replace", LIVE, "--keep-original", PREVIOUS, "--yes"],
                json,
            );
            rejected(root, &out, 2);
            let diagnostic = String::from_utf8_lossy(&out.stderr);
            assert!(diagnostic.contains("preserve"), "{out:?}");
            assert_eq!(snapshot(root), before);
        }
        fs::remove_file(sidecar).unwrap();
    }
}

#[tokio::test]
async fn active_shared_lease_refuses_replacement_and_advises_retry() {
    let dir = fixture().await;
    let root = dir.path();
    // This is the same shared directory lease held by a running collection.
    let lease = File::open(root.join(LIVE)).unwrap();
    lease.try_lock_shared().unwrap();
    let before = snapshot(root);
    for json in [false, true] {
        let out = run(
            root,
            ARCHIVE,
            &["--replace", LIVE, "--keep-original", PREVIOUS, "--yes"],
            json,
        );
        rejected(root, &out, 1);
        let diagnostic = String::from_utf8_lossy(&out.stderr).to_lowercase();
        assert!(
            diagnostic.contains("retry") || diagnostic.contains("try again"),
            "missing retry advice: {out:?}"
        );
        assert_eq!(snapshot(root), before);
    }
    drop(lease);
}
