//! Exercise the actual export command using disposable synthetic collections.
use std::{
    ffi::OsStr,
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::{Command, Output},
};

use caskhead::{
    application::{BottleChange, change_bottle, create_bottle, create_release},
    domain::{
        Acquisition, BottleContents, BottleId, BottleMetadata, BottleStatus, ReleaseDetails,
        ReleaseId,
    },
    storage,
};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";
const HEADER: &str = "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes\r\n";

fn command(root: &Path, live: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    command
        .current_dir(root)
        // Neither the generic temp directory nor an ignored data-dir setting should be used.
        .env("TMPDIR", live)
        .env("CASKHEAD_DATA_DIR", live)
        .args(args.iter().map(OsStr::new));
    command
}

fn run(root: &Path, live: &Path, args: &[&str]) -> Output {
    command(root, live, args).output().unwrap()
}

fn assert_redacted(root: &Path, output: &Output) {
    for stream in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(!text.contains("private-"), "unredacted diagnostic: {text}");
        assert!(!text.contains(root.to_str().unwrap()));
    }
}

fn assert_failed(root: &Path, output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
    assert_redacted(root, output);
}

#[tokio::test]
async fn export_csv_all_matching_rows_are_safe_including_committed_wal_data() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-live");
    let ignored = root.join("private-ignored");
    let pool = storage::open(&live).await.unwrap();
    let database = live.join(DATABASE);
    let wal = live.join(format!("{DATABASE}-wal"));
    let database_before = fs::read(&database).unwrap();
    let release = ReleaseId([7; 16]);
    let notes = " =A1,\"private-note\"\r\nsecond line";
    create_release(
        &pool,
        release,
        &ReleaseDetails {
            name: "=1+1".into(),
            notes: Some(notes.into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let labels = BottleMetadata::new(vec!["Gift".into()], vec![]).unwrap();
    for n in 1..=28u128 {
        let id = BottleId(n.to_be_bytes());
        create_bottle(
            &pool,
            id,
            release,
            BottleContents::new(750, 750, BottleStatus::Sealed).unwrap(),
            Acquisition {
                location: Some("@private-shelf".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        change_bottle(&pool, id, 1, BottleChange::Metadata(labels.clone()))
            .await
            .unwrap();
        if n == 27 {
            change_bottle(&pool, id, 2, BottleChange::Archive)
                .await
                .unwrap();
        } else if n == 28 {
            // An active bottle with a matching historical tag must not match.
            change_bottle(
                &pool,
                id,
                2,
                BottleChange::Metadata(BottleMetadata::default()),
            )
            .await
            .unwrap();
        }
    }
    // The active writer pool keeps the committed rows in WAL. No checkpoint or
    // source rewrite is necessary for the separate CLI reader to see them.
    let wal_before = fs::read(&wal).unwrap();
    assert!(!wal_before.is_empty());
    assert_eq!(fs::read(&database).unwrap(), database_before);
    for (include, expected) in [(false, 26), (true, 27)] {
        let filename = if include {
            "private-all.csv"
        } else {
            "private-active.csv"
        };
        let mut args = vec![
            "--data-dir",
            "private-live",
            "export",
            "--format",
            "csv",
            "--output",
            filename,
            "--tag",
            " GIFT ",
            "--json",
        ];
        if include {
            args.push("--include-archived");
        }
        let output = run(root, &ignored, &args);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty());
        assert_redacted(root, &output);
        assert_eq!(output.stdout, b"{\"exported\":true}\n");
        let path = root.join(filename);
        let metadata = fs::symlink_metadata(&path).unwrap();
        assert!(metadata.is_file());
        assert_eq!(metadata.permissions().mode() & 0o077, 0);
        let bytes = fs::read(path).unwrap();
        assert!(bytes.starts_with(HEADER.as_bytes()));
        let rows = csv::Reader::from_reader(&bytes[..])
            .records()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), expected);
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(
                &row[0],
                format!("00000000-0000-0000-0000-{:012x}", index + 1)
            );
            assert_eq!(&row[3], "'=1+1");
            assert_eq!(&row[17], "'@private-shelf");
            assert_eq!(&row[18], r#"["gift"]"#);
            assert_eq!(&row[19], format!("'{notes}"));
        }
        assert_eq!(fs::read(&database).unwrap(), database_before);
        assert_eq!(fs::read(&wal).unwrap(), wal_before);
    }
    assert!(!ignored.exists());
    assert_eq!(fs::read_dir(root).unwrap().count(), 3);
    pool.close().await;
}

#[tokio::test]
async fn export_csv_no_matches_writes_only_the_header() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-live");
    storage::open(&live).await.unwrap().close().await;
    let output = run(
        root,
        &live,
        &[
            "export",
            "--format=csv",
            "--output=private-empty.csv",
            "--tag=private-missing-tag",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_redacted(root, &output);
    assert_eq!(
        output.stdout,
        b"Spreadsheet-safe CSV created; keep the unencrypted file private.\n"
    );
    assert_eq!(
        fs::read(root.join("private-empty.csv")).unwrap(),
        HEADER.as_bytes()
    );
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}

#[test]
fn export_csv_help_and_invalid_arguments_are_redacted_without_accessing_the_store() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-missing");
    let help = run(root, &live, &["export", "--help"]);
    assert!(help.status.success(), "{help:?}");
    let usage = String::from_utf8_lossy(&help.stdout);
    for option in [
        "--format",
        "--output <FILE>",
        "--tag <TAG>",
        "--include-archived",
        "--json",
        "spreadsheet-safe",
    ] {
        assert!(usage.contains(option), "missing {option} in {usage}");
    }
    for args in [
        &["export", "--output=private-new.csv", "--json"][..],
        &["export", "--format=csv"],
        &[
            "export",
            "--format=private-format",
            "--output=private-new.csv",
        ],
        &[
            "export",
            "--format=csv",
            "--output=private-new.csv",
            "--raw",
        ],
        &[
            "export",
            "--format=csv",
            "--output=private-new.csv",
            "--output=private-duplicate.csv",
        ],
        &[
            "--data-dir",
            "private-missing",
            "export",
            "--format=csv",
            "--output=private-new.csv",
            "private-stray",
        ],
        &[
            "export",
            "--format=csv",
            "--output=private-new.csv",
            "--tag=",
            "--json",
        ],
        &[
            "export",
            "--format=csv",
            "--output=private-new.csv",
            "--json=private-value",
        ],
    ] {
        assert_failed(root, &run(root, &live, args), 2);
    }
    let overlong_tag = format!("--tag=private-{}", "é".repeat(30));
    assert_failed(
        root,
        &run(
            root,
            &live,
            &[
                "export",
                "--format=csv",
                "--output=private-new.csv",
                &overlong_tag,
            ],
        ),
        2,
    );
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[tokio::test]
async fn export_csv_rejects_unsafe_destinations_without_touching_previous_files() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-live");
    storage::open(&live).await.unwrap().close().await;
    let database = live.join(DATABASE);
    let before = fs::read(&database).unwrap();
    let existing = root.join("private-existing.csv");
    fs::write(&existing, b"private-previous-export").unwrap();
    let dangling = root.join("private-dangling.csv");
    let missing = live.join("private-absent.csv");
    symlink(&missing, &dangling).unwrap();
    symlink(&live, root.join("private-alias")).unwrap();
    for path in [
        "private-existing.csv",
        "private-dangling.csv",
        "private-live/private-absent.csv",
        "private-alias/private-absent.csv",
        "private-absent-dir/result.csv",
        "private-not-file/",
        "private-not-file/.",
    ] {
        assert_failed(
            root,
            &run(
                root,
                &live,
                &["export", "--format=csv", "--output", path, "--json"],
            ),
            1,
        );
    }
    assert_eq!(fs::read(&existing).unwrap(), b"private-previous-export");
    assert_eq!(fs::read_link(&dangling).unwrap(), missing);
    assert!(!missing.exists());
    assert_eq!(fs::read(&database).unwrap(), before);
    assert_eq!(fs::read_dir(root).unwrap().count(), 4);
}

#[tokio::test]
async fn export_csv_never_initializes_or_upgrades_the_source() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-live");
    let attempt = || {
        assert_failed(
            root,
            &run(
                root,
                &live,
                &["export", "--format=csv", "--output=private-new.csv"],
            ),
            1,
        );
        assert!(!root.join("private-new.csv").exists());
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
}

#[tokio::test]
async fn export_csv_overflow_does_not_publish_or_leave_staging() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-live");
    let pool = storage::open(&live).await.unwrap();
    let release = ReleaseId([7; 16]);
    let prefix = "=1+1, \"private-note\"\r\n";
    let notes = format!("{prefix}{}", "x".repeat(16 * 1024 - prefix.len()));
    create_release(
        &pool,
        release,
        &ReleaseDetails {
            name: "=Synthetic".into(),
            notes: Some(notes.clone()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    // 4,097 copies of a valid 16 KiB note exceed 64 MiB even before CSV
    // framing. Share one release and insert the bottles in a single statement.
    sqlx::query(
        "WITH RECURSIVE nums(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM nums WHERE n<4097)
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
         SELECT unhex(printf('%032x',n)),?,750,750,'sealed' FROM nums",
    )
    .bind(release.0)
    .execute(&pool)
    .await
    .unwrap();
    let labels = BottleMetadata::new(vec!["small".into()], vec![]).unwrap();
    for n in [2u128, 4097] {
        change_bottle(
            &pool,
            BottleId(n.to_be_bytes()),
            1,
            BottleChange::Metadata(labels.clone()),
        )
        .await
        .unwrap();
    }
    pool.close().await;
    let database = live.join(DATABASE);
    let before = fs::read(&database).unwrap();
    let path = root.join("private-large.csv");
    let mut args = vec!["export", "--format=csv", "--output=private-large.csv"];
    let output = run(root, &live, &args);
    assert_failed(root, &output, 1);
    assert!(String::from_utf8_lossy(&output.stderr).contains("64 MiB"));
    assert!(!path.exists());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    assert_eq!(fs::read(&database).unwrap(), before);

    args.extend(["--tag", "small", "--json"]);
    let output = run(root, &live, &args);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_redacted(root, &output);
    assert_eq!(output.stdout, b"{\"exported\":true}\n");
    let bytes = fs::read(path).unwrap();
    assert!(bytes.starts_with(HEADER.as_bytes()));
    let mut csv = csv::Reader::from_reader(&bytes[..]);
    let mut rows = csv.records();
    let protected_notes = format!("'{notes}");
    for id in [
        "00000000-0000-0000-0000-000000000002",
        "00000000-0000-0000-0000-000000001001",
    ] {
        let row = rows.next().unwrap().unwrap();
        assert_eq!(&row[0], id);
        assert_eq!(&row[3], "'=Synthetic");
        assert_eq!(&row[18], r#"["small"]"#);
        assert_eq!(&row[19], protected_notes.as_str());
    }
    assert!(rows.next().is_none());
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    assert_eq!(fs::read(&database).unwrap(), before);
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn export_csv_json_confirmation_failure_leaves_the_complete_private_file() {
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
            "--format=csv",
            "--output=private-export.csv",
            "--json",
        ],
    )
    .stdout(full)
    .output()
    .unwrap();
    assert_failed(root, &output, 1);
    let warning = String::from_utf8_lossy(&output.stderr);
    assert!(warning.contains("export created but the confirmation could not be written"));
    let path = root.join("private-export.csv");
    let metadata = fs::symlink_metadata(&path).unwrap();
    assert!(metadata.is_file());
    assert_eq!(metadata.permissions().mode() & 0o077, 0);
    assert_eq!(fs::read(path).unwrap(), HEADER.as_bytes());
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}
