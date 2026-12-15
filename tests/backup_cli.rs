use std::{
    ffi::OsStr,
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::{Command, Output},
};

use caskhead::storage;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";

fn command(root: &Path, live: &Path, args: &[&OsStr]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    cmd.current_dir(root)
        .env("TMPDIR", root)
        .env("CASKHEAD_DATA_DIR", live)
        .args(args);
    cmd
}

fn run(root: &Path, live: &Path, args: &[&OsStr]) -> Output {
    command(root, live, args).output().unwrap()
}

fn assert_redacted(root: &Path, output: &Output) {
    for stream in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(!text.contains("private-"));
        assert!(!text.contains(root.to_str().unwrap()));
    }
}

fn assert_failed(root: &Path, output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code));
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
    assert_redacted(root, output);
}

#[tokio::test]
async fn backup_preserves_committed_wal_data_in_a_private_zip_without_the_source() {
    assert_wal_backup_round_trip(false).await;
}

#[tokio::test]
async fn json_backup_and_preview_report_only_success_flags() {
    assert_wal_backup_round_trip(true).await;
}

async fn assert_wal_backup_round_trip(json: bool) {
    let root = tempdir().unwrap();
    let live = root.path().join("private-live-dir");
    let ignored = root.path().join("private-ignored-dir");
    let pool = storage::open(&live).await.unwrap();
    let database = live.join(DATABASE);
    let wal = live.join("caskhead.sqlite3-wal");
    let before = fs::read(&database).unwrap();
    // Keep the writer open so the committed row stays in the WAL.
    let mut writer = pool.acquire().await.unwrap();
    sqlx::raw_sql(
        "PRAGMA wal_autocheckpoint=0;
         INSERT INTO distillery(id, name) VALUES (zeroblob(16), 'private-synthetic-distillery');",
    )
    .execute(&mut *writer)
    .await
    .unwrap();
    let wal_before = fs::read(&wal).unwrap();
    assert!(!wal_before.is_empty());
    assert_eq!(fs::read(&database).unwrap(), before);
    let filename = "private-backup.zip";
    let mut backup = command(
        root.path(),
        &ignored,
        &[
            "backup".as_ref(),
            "--data-dir".as_ref(),
            live.as_os_str(),
            "--output".as_ref(),
            filename.as_ref(),
        ],
    );
    let report: &[u8] = if json {
        backup.arg("--json");
        b"{\"created\":true}\n"
    } else {
        b"Backup created; verify it with restore FILE --preview.\n"
    };
    let output = backup.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, report);
    assert!(output.stderr.is_empty());
    assert_redacted(root.path(), &output);
    assert!(!ignored.exists());
    assert_eq!(fs::read(&database).unwrap(), before);
    assert_eq!(fs::read(&wal).unwrap(), wal_before);
    drop(writer);
    pool.close().await;
    fs::remove_dir_all(&live).unwrap();

    let archive = root.path().join(filename);
    let metadata = fs::symlink_metadata(&archive).unwrap();
    assert!(metadata.is_file());
    assert_eq!(metadata.permissions().mode() & 0o077, 0);
    let bytes = fs::read(&archive).unwrap();
    let mut restore = command(
        root.path(),
        &ignored,
        &[
            "restore".as_ref(),
            archive.as_os_str(),
            "--preview".as_ref(),
        ],
    );
    let report: &[u8] = if json {
        restore.arg("--json");
        b"{\"verified\":true}\n"
    } else {
        b"Backup verified; no live data was changed.\n"
    };
    let preview = restore.output().unwrap();
    assert!(preview.status.success(), "{preview:?}");
    assert_eq!(preview.stdout, report);
    assert!(preview.stderr.is_empty());
    assert_redacted(root.path(), &preview);
    assert!(!ignored.exists());
    assert_eq!(fs::read(&archive).unwrap(), bytes);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);

    let scratch = storage::restore_scratch(&archive, root.path())
        .await
        .unwrap();
    let copy = storage::open(scratch.path()).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT name FROM distillery")
        .fetch_one(&copy)
        .await
        .unwrap();
    assert_eq!(name, "private-synthetic-distillery");
    copy.close().await;
    scratch.close().unwrap();
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn lost_backup_confirmation_returns_one_and_keeps_the_published_zip() {
    use std::process::Stdio;

    let root = tempdir().unwrap();
    let live = root.path().join("private-live-dir");
    storage::open(&live).await.unwrap().close().await;
    let archive = root.path().join("private-backup.zip");

    for json in [false, true] {
        let full = fs::File::options().write(true).open("/dev/full").unwrap();
        let mut backup = command(
            root.path(),
            &live,
            &["backup".as_ref(), "--output".as_ref(), archive.as_os_str()],
        );
        if json {
            backup.arg("--json");
        }
        let failed = backup
            .stdout(Stdio::from(full))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert_failed(root.path(), &failed, 1);
        assert!(
            failed
                .stderr
                .starts_with(b"caskhead: backup created but confirmation failed")
        );
        let published = fs::read(&archive).unwrap();
        let retry = backup.stdout(Stdio::piped()).output().unwrap();
        assert_failed(root.path(), &retry, 1);
        assert_eq!(fs::read(&archive).unwrap(), published);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);

        let scratch = storage::restore_scratch(&archive, root.path())
            .await
            .unwrap();
        scratch.close().unwrap();
        fs::remove_file(&archive).unwrap();
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}

#[tokio::test]
async fn backup_rejects_missing_historical_photo_and_preserves_previous_zip() {
    use caskhead::{
        application::{
            bottle_photo, bottle_revision, create_release_with_bottle, set_bottle_photo,
        },
        domain::{BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId},
        media::{Photo, PhotoProcessor},
    };

    async fn picture(value: u8) -> Photo {
        let mut input = Vec::new();
        let mut writer = png::Encoder::new(&mut input, 2, 1).write_header().unwrap();
        writer.write_image_data(&[0, value]).unwrap();
        writer.finish().unwrap();
        PhotoProcessor::default().prepare(input).await.unwrap()
    }

    let root = tempdir().unwrap();
    let live = root.path().join("private-live-dir");
    let pool = storage::open(&live).await.unwrap();
    let id = BottleId([1; 16]);
    let initial = create_release_with_bottle(
        &pool,
        ReleaseId([2; 16]),
        &ReleaseDetails {
            name: "Synthetic".into(),
            ..Default::default()
        },
        id,
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap(),
        Default::default(),
    )
    .await
    .unwrap();
    let photo = picture(7).await;
    let first_png = photo.png().to_vec();
    let first = set_bottle_photo(&pool, id, initial.revision, photo)
        .await
        .unwrap();
    let photos = live.join("photos");
    let only_photo = || {
        let mut files = fs::read_dir(&photos).unwrap();
        let path = files.next().unwrap().unwrap().path();
        assert!(files.next().is_none());
        path
    };
    // Before replacement, the only file is the one that will become historical.
    let historical_file = only_photo();
    assert_eq!(fs::read(&historical_file).unwrap(), first_png);
    let replacement = picture(99).await;
    let current_png = replacement.png().to_vec();
    let current = set_bottle_photo(&pool, id, first.revision, replacement)
        .await
        .unwrap();
    assert_eq!((first.revision, current.revision), (2, 3));
    assert_ne!(first_png, current_png);
    pool.close().await;

    let backup = |destination: &Path| {
        run(
            root.path(),
            &live,
            &[
                "backup".as_ref(),
                "--output".as_ref(),
                destination.as_os_str(),
            ],
        )
    };
    let archive = root.path().join("private-backup.zip");
    let output = backup(&archive);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_redacted(root.path(), &output);
    let original = fs::read(&archive).unwrap();

    fs::remove_file(historical_file).unwrap();
    let current_file = only_photo();
    assert_eq!(fs::read(&current_file).unwrap(), current_png);
    let database = live.join(DATABASE);
    let database_before = fs::read(&database).unwrap();

    let second = root.path().join("private-second.zip");
    assert_failed(root.path(), &backup(&second), 1);
    assert!(!second.exists());
    assert_eq!(fs::read(&archive).unwrap(), original);
    assert_eq!(fs::read(&database).unwrap(), database_before);
    assert_eq!(only_photo(), current_file);
    assert_eq!(fs::read(&current_file).unwrap(), current_png);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);

    fs::remove_dir_all(&live).unwrap();
    let preview = run(
        root.path(),
        &live,
        &[
            "restore".as_ref(),
            archive.as_os_str(),
            "--preview".as_ref(),
        ],
    );
    assert!(preview.status.success(), "{preview:?}");
    assert!(preview.stderr.is_empty());
    assert!(String::from_utf8_lossy(&preview.stdout).contains("Backup verified"));
    assert_redacted(root.path(), &preview);
    assert_eq!(fs::read(&archive).unwrap(), original);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);

    let scratch = storage::restore_scratch(&archive, root.path())
        .await
        .unwrap();
    let copy = storage::open(scratch.path()).await.unwrap();
    for (expected, png) in [(first, first_png), (current, current_png)] {
        let revision = expected.revision;
        assert_eq!(
            bottle_revision(&copy, id, revision).await.unwrap(),
            expected
        );
        assert_eq!(bottle_photo(&copy, id, revision).await.unwrap(), Some(png));
    }
    copy.close().await;
    scratch.close().unwrap();
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn backup_leaves_existing_destination_and_dangling_symlink_unchanged() {
    let root = tempdir().unwrap();
    let live = root.path().join("private-live-dir");
    storage::open(&live).await.unwrap().close().await;
    let database = live.join(DATABASE);
    let before = fs::read(&database).unwrap();
    let destination = root.path().join("private-existing.zip");
    fs::write(&destination, b"private-previous-backup").unwrap();
    let dangling = root.path().join("private-dangling.zip");
    let target = root.path().join("private-absent-target.zip");
    symlink(&target, &dangling).unwrap();
    for json in [false, true] {
        for path in [&destination, &dangling] {
            let mut backup = command(
                root.path(),
                &live,
                &["backup".as_ref(), "--output".as_ref(), path.as_os_str()],
            );
            if json {
                backup.arg("--json");
            }
            assert_failed(root.path(), &backup.output().unwrap(), 1);
        }
        assert_eq!(fs::read(&destination).unwrap(), b"private-previous-backup");
        assert_eq!(fs::read_link(&dangling).unwrap(), target);
        assert!(!target.exists());
        assert_eq!(fs::read(&database).unwrap(), before);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 3);
    }
}

#[tokio::test]
async fn backup_refuses_missing_empty_invalid_or_old_store_without_initializing_or_upgrading() {
    let root = tempdir().unwrap();
    let missing = root.path().join("private-missing-dir");
    let live = root.path().join("private-live-dir");
    fs::create_dir(&live).unwrap();
    let database = live.join(DATABASE);
    let destination = root.path().join("private-backup.zip");
    let attempt = |source: &Path| {
        let output = run(
            root.path(),
            source,
            &[
                "backup".as_ref(),
                "--output".as_ref(),
                destination.as_os_str(),
            ],
        );
        assert_failed(root.path(), &output, 1);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    };
    attempt(&missing);
    assert!(!missing.exists());
    attempt(&live);
    assert_eq!(fs::read_dir(&live).unwrap().count(), 0);
    for bytes in [&b""[..], &b"private-not-a-database"[..]] {
        fs::write(&database, bytes).unwrap();
        attempt(&live);
        assert_eq!(fs::read(&database).unwrap(), bytes);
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
    attempt(&live);
    assert_eq!(fs::read(&database).unwrap(), before);
    assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
}

#[tokio::test]
async fn backup_does_not_follow_a_symlink_to_a_current_database() {
    let root = tempdir().unwrap();
    let source = root.path().join("private-current-dir");
    let live = root.path().join("private-alias-dir");
    storage::open(&source).await.unwrap().close().await;
    fs::create_dir(&live).unwrap();
    let database = source.join(DATABASE);
    let before = fs::read(&database).unwrap();
    let link = live.join(DATABASE);
    symlink(&database, &link).unwrap();
    let output = run(
        root.path(),
        &live,
        &["backup".as_ref(), "--output=private-backup.zip".as_ref()],
    );
    assert_failed(root.path(), &output, 1);
    assert_eq!(fs::read_link(&link).unwrap(), database);
    assert_eq!(fs::read(&database).unwrap(), before);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
    assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
}

#[tokio::test]
async fn backup_opener_forbids_writes_and_refuses_non_regular_sidecars() {
    let root = tempdir().unwrap();
    let live = root.path().join("private-live-dir");
    storage::open(&live).await.unwrap().close().await;
    let pool = storage::open_current_read_only(&live).await.unwrap();
    let error = sqlx::query("CREATE TABLE unexpected (id INTEGER)")
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("8")
    );
    pool.close().await;

    let target = root.path().join("private-target");
    fs::write(&target, b"untouched").unwrap();
    for suffix in ["-wal", "-shm", "-journal"] {
        let path = live.join(format!("{DATABASE}{suffix}"));
        // Only the disposable fixture may have SQLite-created sidecars.
        if path.exists() {
            fs::remove_file(&path).unwrap();
        }
        symlink(&target, &path).unwrap();
        let output = run(
            root.path(),
            &live,
            &["backup".as_ref(), "--output=private-output.zip".as_ref()],
        );
        assert_failed(root.path(), &output, 1);
        assert!(!root.path().join("private-output.zip").exists());
        assert_eq!(fs::read_link(&path).unwrap(), target);
        assert_eq!(fs::read(&target).unwrap(), b"untouched");
        fs::remove_file(path).unwrap();
    }
}

#[tokio::test]
async fn backup_refuses_shared_memory_hard_link_without_changing_previous_backup() {
    let root = tempdir().unwrap();
    let live = root.path().join("private-live-dir");
    let pool = storage::open(&live).await.unwrap();
    let previous = root.path().join("private-previous.zip");
    storage::backup_zip(&pool, &previous).await.unwrap();
    pool.close().await;
    let original = fs::read(&previous).unwrap();
    let database = fs::read(live.join(DATABASE)).unwrap();
    let shm = live.join("caskhead.sqlite3-shm");
    // Replace only this closed, disposable fixture's coordination file.
    if shm.exists() {
        fs::remove_file(&shm).unwrap();
    }
    fs::hard_link(&previous, &shm).unwrap();

    let output = run(
        root.path(),
        &live,
        &["backup".as_ref(), "--output=private-new.zip".as_ref()],
    );
    assert!(fs::read(&previous).unwrap() == original);
    assert!(fs::read(&shm).unwrap() == original);
    assert!(fs::read(live.join(DATABASE)).unwrap() == database);
    assert_failed(root.path(), &output, 1);
    assert!(!root.path().join("private-new.zip").exists());
}

#[test]
fn backup_requires_output_and_does_not_echo_malformed_paths() {
    let root = tempdir().unwrap();
    let live = root.path().join("private-live-dir");
    let help = run(root.path(), &live, &["backup".as_ref(), "--help".as_ref()]);
    assert!(help.status.success());
    let usage = String::from_utf8_lossy(&help.stdout);
    assert!(usage.contains("--output <FILE>"));
    assert!(usage.contains("unencrypted"));
    for args in [
        &["backup"][..],
        &["backup", "--output"],
        &["backup", "private-stray-positional"],
        &[
            "backup",
            "--output",
            "private-output.zip",
            "--output=private-extra.zip",
        ],
        &[
            "--data-dir=private-live-dir",
            "backup",
            "private-extra-path",
        ],
        &[
            "--private-bad-flag",
            "backup",
            "--output=private-output.zip",
        ],
    ] {
        let args: Vec<_> = args.iter().map(OsStr::new).collect();
        let output = run(root.path(), &live, &args);
        assert_failed(root.path(), &output, 2);
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}
