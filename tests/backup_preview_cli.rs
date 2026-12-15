use std::{
    ffi::OsStr,
    fs,
    path::Path,
    process::{Command, Output},
};

use caskhead::storage;
use tempfile::tempdir;

fn command(root: &Path, live: &Path, args: &[&OsStr]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    cmd.env("TMPDIR", root)
        .env("CASKHEAD_DATA_DIR", live)
        .args(args);
    cmd
}

fn run(root: &Path, live: &Path, args: &[&OsStr]) -> Output {
    command(root, live, args).output().unwrap()
}

fn preview_command(root: &Path, live: &Path, archive: &Path, json: bool) -> Command {
    let mut cmd = command(
        root,
        live,
        &[
            "restore".as_ref(),
            archive.as_os_str(),
            "--preview".as_ref(),
        ],
    );
    if json {
        cmd.arg("--json");
    }
    cmd
}

fn no_disclosure(output: &Output, secret: &str) {
    assert!(!String::from_utf8_lossy(&output.stdout).contains(secret));
    assert!(!String::from_utf8_lossy(&output.stderr).contains(secret));
}

fn assert_redacted(root: &Path, output: &Output) {
    no_disclosure(output, root.to_str().unwrap());
    no_disclosure(output, "private-");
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
    for json in [false, true] {
        let mut preview = preview_command(root.path(), &live, &archive, json);
        let report: &[u8] = if json {
            // A path below the archive cannot be opened or initialized as a live store.
            preview
                .arg("--data-dir")
                .arg(archive.join("private-not-a-directory"));
            b"{\"verified\":true}\n"
        } else {
            b"Backup verified; no live data was changed.\n"
        };
        let output = preview.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, report);
        assert!(output.stderr.is_empty());
        assert_redacted(root.path(), &output);
        assert!(!live.exists());
        assert_eq!(fs::read(&archive).unwrap(), bytes);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }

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
    for json in [false, true] {
        let failed = preview_command(root.path(), &live, &archive, json)
            .arg("--data-dir")
            .arg(source.path())
            .output()
            .unwrap();
        assert_eq!(failed.status.code(), Some(2), "{failed:?}");
        assert!(failed.stdout.is_empty(), "{failed:?}");
        assert!(
            failed
                .stderr
                .starts_with(b"caskhead: invalid or unsupported backup")
        );
        assert_redacted(root.path(), &failed);
        no_disclosure(&failed, source.path().to_str().unwrap());
        assert_eq!(fs::read(&database).unwrap(), before);
        assert_eq!(fs::read(&archive).unwrap(), damaged);
        assert!(!live.exists());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn lost_preview_confirmation_returns_one_and_cleans_scratch() {
    use std::process::Stdio;

    let root = tempdir().unwrap();
    let source = tempdir().unwrap();
    let pool = storage::open(source.path()).await.unwrap();
    let archive = root.path().join("private-archive-name.zip");
    storage::backup_zip(&pool, &archive).await.unwrap();
    pool.close().await;
    source.close().unwrap();
    let bytes = fs::read(&archive).unwrap();
    let live = root.path().join("private-live-name");

    for json in [false, true] {
        let full = fs::File::options().write(true).open("/dev/full").unwrap();
        let failed = preview_command(root.path(), &live, &archive, json)
            .stdout(Stdio::from(full))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert_eq!(failed.status.code(), Some(1), "{failed:?}");
        assert!(
            failed
                .stderr
                .starts_with(b"caskhead: backup verified but confirmation failed"),
            "{failed:?}"
        );
        assert_redacted(root.path(), &failed);
        assert_eq!(fs::read(&archive).unwrap(), bytes);
        assert!(!live.exists());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}

#[test]
fn damaged_backup_is_rejected_and_cleaned_up() {
    let root = tempdir().unwrap();
    let archive = root.path().join("private-archive-name.zip");
    let bytes = b"private archive contents not a zip";
    fs::write(&archive, bytes).unwrap();
    let live = root.path().join("private-live-name");
    for json in [false, true] {
        let output = preview_command(root.path(), &live, &archive, json)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
        assert!(!live.exists());
        assert_eq!(fs::read(&archive).unwrap(), bytes);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        assert_redacted(root.path(), &output);
        no_disclosure(&output, "private archive contents");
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
