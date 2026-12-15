//! Actual CLI JSON exports use only synthetic collections and destinations.
use std::{
    ffi::OsStr,
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::{Command, Output},
};

use caskhead::{
    application::{BottleChange, change_bottle, create_bottle, create_release},
    domain::{Acquisition, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId},
    storage,
};
use serde_json::Value;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";

fn command(root: &Path, live: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    command
        .current_dir(root)
        .env("TMPDIR", live)
        .env("CASKHEAD_DATA_DIR", live)
        .args(args.iter().map(OsStr::new));
    command
}

fn run(root: &Path, live: &Path, args: &[&str]) -> Output {
    command(root, live, args).output().unwrap()
}

fn redacted(root: &Path, output: &Output) {
    for stream in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(!text.contains("private-"), "unredacted diagnostic: {text}");
        assert!(
            !text.contains(root.to_str().unwrap()),
            "unredacted path: {text}"
        );
    }
}

fn failed(root: &Path, output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
    redacted(root, output);
}

#[tokio::test]
async fn json_export_is_a_private_full_versioned_snapshot() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-live");
    let ignored = root.join("private-ignored");
    let pool = storage::open(&live).await.unwrap();
    let release = ReleaseId([0xab; 16]);
    create_release(
        &pool,
        release,
        &ReleaseDetails {
            name: "private-release".into(),
            notes: Some("private-release-note".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    for n in 1..=2u128 {
        let id = BottleId(n.to_be_bytes());
        create_bottle(
            &pool,
            id,
            release,
            BottleContents::new(750, 750, BottleStatus::Sealed).unwrap(),
            Acquisition {
                location: Some("private-shelf".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        if n == 2 {
            change_bottle(&pool, id, 1, BottleChange::Archive)
                .await
                .unwrap();
        }
    }
    // The active writer also exercises reading committed, uncheckpointed WAL data.
    let database = live.join(DATABASE);
    let before = fs::read(&database).unwrap();
    let wal = live.join(format!("{DATABASE}-wal"));
    let wal_before = fs::read(&wal).unwrap();
    let output = run(
        root,
        &ignored,
        &[
            "--data-dir",
            "private-live",
            "export",
            "--format",
            "json",
            "--output",
            "private-export.json",
            "--json",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_eq!(output.stdout, b"{\"exported\":true}\n");
    redacted(root, &output);
    let file = root.join("private-export.json");
    let metadata = fs::symlink_metadata(&file).unwrap();
    assert!(metadata.is_file());
    assert_eq!(metadata.permissions().mode() & 0o077, 0);
    let json: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert!(json["exported_at"].as_str().is_some_and(|s| !s.is_empty()));
    let entities = &json["entities"];
    assert!(entities.is_object());
    let release_id = "abababab-abab-abab-abab-abababababab";
    let release_row = &entities["release"][0];
    assert_eq!(release_row["id"], release_id);
    assert_eq!(release_row["name"], "private-release");
    assert_eq!(release_row["notes"], "private-release-note");
    assert_eq!(release_row["revision"], "1");
    let bottles = entities["bottle"].as_array().unwrap();
    assert_eq!(bottles.len(), 2);
    for (row, id, revision, archived) in [
        (
            &bottles[0],
            "00000000-0000-0000-0000-000000000001",
            "1",
            false,
        ),
        (
            &bottles[1],
            "00000000-0000-0000-0000-000000000002",
            "2",
            true,
        ),
    ] {
        assert_eq!(row["id"], id);
        assert_eq!(row["release_id"], release_id);
        assert_eq!(row["revision"], revision);
        assert_eq!(row["location"], "private-shelf");
        assert_eq!(!row["archive_at"].is_null(), archived);
    }
    let history = entities["bottle_history"].as_array().unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0]["bottle_id"], bottles[1]["id"]);
    assert_eq!(history[0]["revision"], "1");

    let text = run(
        root,
        &live,
        &[
            "export",
            "--format=json",
            "--output=private-text-report.json",
        ],
    );
    assert!(text.status.success(), "{text:?}");
    assert!(text.stderr.is_empty());
    assert_eq!(
        text.stdout,
        b"JSON export created; keep the unencrypted file private.\n"
    );
    redacted(root, &text);
    let text_json: Value =
        serde_json::from_slice(&fs::read(root.join("private-text-report.json")).unwrap()).unwrap();
    assert_eq!(text_json["schema_version"], json["schema_version"]);
    assert_eq!(&text_json["entities"], entities);
    assert_eq!(fs::read(database).unwrap(), before);
    assert_eq!(fs::read(wal).unwrap(), wal_before);
    assert!(!ignored.exists());
    assert_eq!(fs::read_dir(root).unwrap().count(), 3);
    pool.close().await;
}

#[tokio::test]
async fn json_export_rejects_existing_symlinks_and_data_dir_aliases_without_debris() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-live");
    storage::open(&live).await.unwrap().close().await;
    let database = live.join(DATABASE);
    let before = fs::read(&database).unwrap();
    let existing = root.join("private-existing.json");
    fs::write(&existing, b"private-previous-export").unwrap();
    let dangling = root.join("private-dangling.json");
    let missing = live.join("private-absent.json");
    symlink(&missing, &dangling).unwrap();
    let link = root.join("private-link.json");
    symlink(&existing, &link).unwrap();
    symlink(&live, root.join("private-alias")).unwrap();
    for path in [
        "private-existing.json",
        "private-link.json",
        "private-dangling.json",
        "private-live/private-absent.json",
        "private-alias/private-absent.json",
        "private-absent-dir/result.json",
    ] {
        failed(
            root,
            &run(
                root,
                &live,
                &["export", "--format=json", "--output", path, "--json"],
            ),
            1,
        );
        assert_eq!(fs::read_dir(root).unwrap().count(), 5);
    }
    assert_eq!(fs::read(&existing).unwrap(), b"private-previous-export");
    assert_eq!(fs::read_link(&link).unwrap(), existing);
    assert_eq!(fs::read_link(&dangling).unwrap(), missing);
    assert!(!missing.exists());
    assert_eq!(fs::read(database).unwrap(), before);
}

#[tokio::test]
async fn invalid_utf8_in_a_late_record_never_publishes_a_lossy_snapshot() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-live");
    let pool = storage::open(&live).await.unwrap();
    // SQLite permits invalid UTF-8 in TEXT. Fail after staging earlier records,
    // rather than silently substituting a replacement character in private notes.
    sqlx::raw_sql(
        "INSERT INTO release(id, name, notes) VALUES(zeroblob(16), 'private-name', printf('%010000d', 0));
         INSERT INTO wishlist(id, draft_name, priority, notes)
         VALUES(zeroblob(16), 'private-wish', 'high', 'private-note' || CAST(x'ff' AS TEXT));",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    storage::open_current_read_only(&live)
        .await
        .unwrap()
        .close()
        .await;
    let output = run(
        root,
        &live,
        &[
            "export",
            "--format=json",
            "--output=private-new.json",
            "--json",
        ],
    );
    failed(root, &output, 1);
    assert!(!root.join("private-new.json").exists());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[tokio::test]
async fn json_export_never_creates_or_upgrades_the_source() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-live");
    let attempt = || {
        failed(
            root,
            &run(
                root,
                &live,
                &["export", "--format=json", "--output=private-new.json"],
            ),
            1,
        );
        assert!(!root.join("private-new.json").exists());
    };
    attempt();
    assert!(!live.exists());
    fs::create_dir(&live).unwrap();
    attempt();
    assert_eq!(fs::read_dir(&live).unwrap().count(), 0);
    let database = live.join(DATABASE);
    fs::write(&database, b"private-invalid-database").unwrap();
    attempt();
    assert_eq!(fs::read(&database).unwrap(), b"private-invalid-database");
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
    attempt();
    assert_eq!(fs::read(&database).unwrap(), before);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
}

#[test]
fn json_export_rejects_csv_only_filters_as_usage_errors_before_store_access() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-missing");
    for args in [
        &[
            "export",
            "--format=json",
            "--output=private-new.json",
            "--tag=private-tag",
            "--json",
        ][..],
        &[
            "export",
            "--format=json",
            "--output=private-new.json",
            "--include-archived",
        ],
    ] {
        failed(root, &run(root, &live, args), 2);
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn json_export_json_confirmation_failure_leaves_the_complete_private_file() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-live");
    storage::open(&live).await.unwrap().close().await;
    let full = fs::File::options().write(true).open("/dev/full").unwrap();
    let output = command(
        root,
        &live,
        &[
            "export",
            "--format=json",
            "--output=private-export.json",
            "--json",
        ],
    )
    .stdout(full)
    .output()
    .unwrap();
    failed(root, &output, 1);
    let warning = String::from_utf8_lossy(&output.stderr);
    assert!(warning.contains("export created but the confirmation could not be written"));
    let path = root.join("private-export.json");
    let metadata = fs::symlink_metadata(&path).unwrap();
    assert!(metadata.is_file());
    assert_eq!(metadata.permissions().mode() & 0o077, 0);
    let snapshot: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(snapshot["schema_version"], 1);
    assert!(
        snapshot["exported_at"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );
    let entities = snapshot["entities"].as_object().unwrap();
    assert_eq!(entities.len(), 19);
    assert!(
        entities
            .values()
            .all(|rows| rows.as_array().unwrap().is_empty())
    );
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}
