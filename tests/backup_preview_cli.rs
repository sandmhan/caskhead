use std::{fs, path::Path, process::Command};

use caskhead::storage;
use tempfile::tempdir;

fn run(root: &Path, live: &Path, args: &[&std::ffi::OsStr]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .env("TMPDIR", root)
        .env("CASKHEAD_DATA_DIR", live)
        .args(args)
        .output()
        .unwrap()
}

fn no_disclosure(output: &std::process::Output, secret: &str) {
    assert!(!String::from_utf8_lossy(&output.stdout).contains(secret));
    assert!(!String::from_utf8_lossy(&output.stderr).contains(secret));
}

#[tokio::test]
async fn preview_validates_and_cleans_up_without_touching_live_data_or_archive() {
    let root = tempdir().unwrap();
    let source = tempdir().unwrap();
    let pool = storage::open(source.path()).await.unwrap();
    let archive = root.path().join("private-archive-name.zip");
    storage::backup_zip(&pool, &archive).await.unwrap();
    pool.close().await;
    let bytes = fs::read(&archive).unwrap();
    let live = root.path().join("private-live-name");
    let output = run(
        root.path(),
        &live,
        &[
            "restore".as_ref(),
            archive.as_os_str(),
            "--preview".as_ref(),
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!live.exists());
    assert_eq!(fs::read(&archive).unwrap(), bytes);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    no_disclosure(&output, "private-archive-name");
    no_disclosure(&output, "private-live-name");
    assert!(output.stderr.is_empty());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Backup verified"));

    // An explicit data directory containing an existing collection must also
    // be ignored. A damaged copy must not trigger migration or replacement.
    let database = source.path().join("caskhead.sqlite3");
    let before = fs::read(&database).unwrap();
    let mut damaged = bytes;
    let offset = damaged
        .windows(15)
        .position(|w| w == b"SQLite format 3")
        .unwrap();
    damaged[offset] ^= 1;
    fs::write(&archive, &damaged).unwrap();
    let failed = run(
        root.path(),
        &live,
        &[
            "--data-dir".as_ref(),
            source.path().as_os_str(),
            "restore".as_ref(),
            archive.as_os_str(),
            "--preview".as_ref(),
        ],
    );
    assert_eq!(failed.status.code(), Some(2));
    assert_eq!(fs::read(&database).unwrap(), before);
    assert_eq!(fs::read(&archive).unwrap(), damaged);
    assert!(!live.exists());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    no_disclosure(&failed, "private-archive-name");
}

#[test]
fn damaged_backup_is_rejected_and_cleaned_up() {
    let root = tempdir().unwrap();
    let archive = root.path().join("private-archive-name.zip");
    let bytes = b"private archive contents not a zip";
    fs::write(&archive, bytes).unwrap();
    let live = root.path().join("private-live-name");
    let output = run(
        root.path(),
        &live,
        &[
            "restore".as_ref(),
            archive.as_os_str(),
            "--preview".as_ref(),
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
    assert!(!live.exists());
    assert_eq!(fs::read(&archive).unwrap(), bytes);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    for secret in [
        "private-archive-name",
        "private-live-name",
        "private archive contents",
    ] {
        no_disclosure(&output, secret);
    }
}

#[test]
fn missing_archive_does_not_create_live_directory_or_disclose_path() {
    let root = tempdir().unwrap();
    let archive = root.path().join("private-missing-archive.zip");
    let live = root.path().join("private-live-name");
    let output = run(
        root.path(),
        &live,
        &[
            "restore".as_ref(),
            archive.as_os_str(),
            "--preview".as_ref(),
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(!live.exists());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    no_disclosure(&output, "private-missing-archive");
    no_disclosure(&output, "private-live-name");
}

#[test]
fn a_directory_named_restore_does_not_change_serve_errors() {
    let root = tempdir().unwrap();
    let output = run(
        root.path(),
        root.path(),
        &[
            "--data-dir".as_ref(),
            "restore".as_ref(),
            "serve".as_ref(),
            "--port".as_ref(),
            "65536".as_ref(),
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--port"));
}

#[test]
fn restore_without_a_destination_requires_preview_and_rejects_yes() {
    let root = tempdir().unwrap();
    let archive = root.path().join("private-archive-name.zip");
    fs::write(&archive, b"unchanged").unwrap();
    let live = root.path().join("private-live-name");
    for args in [
        vec!["restore".as_ref(), archive.as_os_str()],
        vec![
            "restore".as_ref(),
            archive.as_os_str(),
            "--preview".as_ref(),
            "--yes".as_ref(),
        ],
        vec![
            "restore".as_ref(),
            archive.as_os_str(),
            "--preview".as_ref(),
            "private-extra-path".as_ref(),
        ],
    ] {
        let output = run(root.path(), &live, &args);
        assert_eq!(output.status.code(), Some(2));
        assert!(!live.exists());
        assert_eq!(fs::read(&archive).unwrap(), b"unchanged");
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        no_disclosure(&output, "private-archive-name");
        no_disclosure(&output, "private-live-name");
        no_disclosure(&output, "private-extra-path");
    }
}
