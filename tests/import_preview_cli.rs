//! Partial #15 (F14/F17): exercise CSV preview at the binary boundary.
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use caskhead::storage;
use serde_json::json;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

const HEADER: &str = "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes\r\n";
const ROW: &str = "00000000-0000-0000-0000-000000000001,00000000-0000-0000-0000-000000000002,private-brand,private-name,,,,,,,,750,750,sealed,,,,private-location,[],private-note\r\n";

fn tree(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn visit(base: &Path, dir: &Path, entries: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let name = path.strip_prefix(base).unwrap().to_owned();
            if entry.file_type().unwrap().is_dir() {
                entries.insert(name, None);
                visit(base, &path, entries);
            } else {
                let bytes = fs::read(path).unwrap();
                // SQLite may create or update -shm even on read-only opens. An
                // empty -wal is also coordination state; compare any WAL data.
                if name == Path::new("caskhead.sqlite3-shm")
                    || (name == Path::new("caskhead.sqlite3-wal") && bytes.is_empty())
                {
                    continue;
                }
                entries.insert(name, Some(bytes));
            }
        }
    }
    let mut entries = BTreeMap::new();
    visit(dir, dir, &mut entries);
    entries
}

fn run(root: &Path, live: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .current_dir(root)
        .env("CASKHEAD_DATA_DIR", live)
        .env("TMPDIR", root)
        .args(args)
        .output()
        .unwrap()
}

fn redacted(root: &Path, output: &Output) {
    for stream in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(
            !text.contains(root.to_str().unwrap()),
            "path disclosed: {text}"
        );
        for value in ["private-", "00000000-0000-0000-0000-00000000000"] {
            assert!(!text.contains(value), "private value disclosed: {text}");
        }
    }
}

fn failed(root: &Path, output: &Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
    redacted(root, output);
}

#[tokio::test]
async fn valid_and_repeated_rows_produce_json_without_writing_collection() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-collection");
    let ignored = root.join("private-ignored");
    let writer = storage::open(&live).await.unwrap();
    sqlx::query("INSERT INTO release(id, name) VALUES(zeroblob(16), 'private-saved')")
        .execute(&writer)
        .await
        .unwrap();
    fs::write(live.join("private-sentinel"), b"unchanged").unwrap();
    let before = tree(&live);
    assert!(before.contains_key(Path::new("caskhead.sqlite3-wal")));
    let input = root.join("private-input.csv");

    for (contents, exit, expected) in [
        (
            format!("{HEADER}{ROW}"),
            0,
            json!({"data_records": 1, "issues": []}),
        ),
        (
            format!("{HEADER}{}", ROW.replace("000002,", "000000,")),
            2,
            json!({"data_records": 1, "issues": [
                {"record": 2, "kind": "changed_release"}
            ]}),
        ),
        (
            format!("{HEADER}{}", ROW.replace(",750,750,", ",750,900,")),
            2,
            json!({"data_records": 1, "issues": [
                {"record": 2, "kind": "invalid_field", "field": "remaining_ml"}
            ]}),
        ),
        (
            format!("{HEADER}{ROW}{ROW}"),
            2,
            json!({"data_records": 2, "issues": [
                {"record": 2, "kind": "repeated_bottle_id"},
                {"record": 3, "kind": "repeated_bottle_id"}
            ]}),
        ),
    ] {
        fs::write(&input, &contents).unwrap();
        // Explicit --data-dir must override the environment, including after the subcommand.
        let output = run(
            root,
            &ignored,
            &[
                "import",
                "private-input.csv",
                "--preview",
                "--json",
                "--data-dir",
                "private-collection",
            ],
        );
        assert_eq!(output.status.code(), Some(exit), "{output:?}");
        assert!(output.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap(),
            expected
        );
        redacted(root, &output);
        assert_eq!(tree(&live), before);
        assert_eq!(fs::read(&input).unwrap(), contents.as_bytes());
        assert!(!ignored.exists());
    }

    fs::write(&input, format!("{HEADER}{ROW}")).unwrap();
    let output = run(root, &live, &["import", "private-input.csv", "--preview"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(output.stdout, b"CSV preview: 1 data record, 0 issues\n");
    assert!(output.stderr.is_empty());
    redacted(root, &output);
    assert_eq!(tree(&live), before);
    writer.close().await;
}

#[tokio::test]
async fn malformed_csv_is_fatal_and_never_leaks_or_writes() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-collection");
    storage::open(&live).await.unwrap().close().await;
    let before = tree(&live);
    let input = root.join("private-input.csv");
    // A quoted multiline cell counts as one record. Keep all 20 fields in
    // the next record so it fails on encoding, not on the column count.
    let multiline = ROW.replace("private-note", "\"private-note\r\nsecond line\"");
    let mut contents = format!(
        "{HEADER}{multiline}{}",
        ROW.split_once("private-note").unwrap().0
    )
    .into_bytes();
    contents.extend_from_slice(b"private-invalid-utf8-\xff\r\n");
    fs::write(&input, &contents).unwrap();
    let output = run(
        root,
        &live,
        &["import", "private-input.csv", "--preview", "--json"],
    );
    failed(root, &output, 2);
    assert_eq!(output.stderr, b"caskhead: CSV record 3: invalid UTF-8\n");
    assert_eq!(tree(&live), before);
    assert_eq!(fs::read(input).unwrap(), contents);
}

#[test]
fn import_help_shows_both_modes_and_invalid_invocations_are_refused() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-collection");
    let help = run(root, &live, &["import", "--help"]);
    assert!(help.status.success(), "{help:?}");
    let usage = String::from_utf8_lossy(&help.stdout);
    for text in [
        "<FILE>",
        "--preview",
        "--yes",
        "--duplicates <POLICY>",
        "Requires --duplicates",
        "Requires --yes",
        "reject",
        "skip",
        "--json",
    ] {
        assert!(usage.contains(text), "missing {text:?}: {usage}");
    }
    for args in [
        &["import", "private-input.csv"][..],
        &["import", "private-input.csv", "--yes"][..],
        &["import", "private-input.csv", "--preview", "--yes"][..],
        &[
            "import",
            "private-input.csv",
            "--preview",
            "--yes=private-value",
        ][..],
        &[
            "--data-dir",
            "private-collection",
            "import",
            "private-input.csv",
            "--preview",
            "private-stray",
        ][..],
    ] {
        failed(root, &run(root, &live, args), 2);
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn rejects_symlink_and_oversize_input_before_opening_collection() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-collection");
    let file = root.join("private-input.csv");
    let link = root.join("private-link.csv");
    fs::write(&file, HEADER).unwrap();
    symlink(&file, &link).unwrap();
    let preview = |name| run(root, &live, &["import", name, "--preview", "--json"]);
    let output = preview("private-link.csv");
    failed(root, &output, 1);
    assert!(String::from_utf8_lossy(&output.stderr).contains("regular CSV file"));
    assert_eq!(fs::read(&file).unwrap(), HEADER.as_bytes());
    assert_eq!(fs::read_link(&link).unwrap(), file);

    const SIZE: u64 = 64 * 1024 * 1024 + 1;
    fs::OpenOptions::new()
        .write(true)
        .open(&file)
        .unwrap()
        .set_len(SIZE)
        .unwrap();
    let output = preview("private-input.csv");
    failed(root, &output, 2);
    assert!(String::from_utf8_lossy(&output.stderr).contains("64 MiB"));
    assert_eq!(fs::metadata(file).unwrap().len(), SIZE);
    assert!(!live.exists());
}

#[tokio::test]
async fn missing_input_or_database_is_operational_failure_without_initialization() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-collection");
    let input = root.join("private-input.csv");
    let contents = format!("{HEADER}{ROW}");
    fs::write(&input, &contents).unwrap();
    failed(
        root,
        &run(
            root,
            &live,
            &["import", "private-input.csv", "--preview", "--json"],
        ),
        1,
    );
    assert!(!live.exists());
    assert_eq!(fs::read(&input).unwrap(), contents.as_bytes());

    storage::open(&live).await.unwrap().close().await;
    let before = tree(&live);
    failed(
        root,
        &run(
            root,
            &live,
            &["import", "private-missing.csv", "--preview", "--json"],
        ),
        1,
    );
    assert_eq!(tree(&live), before);
    assert!(!root.join("private-missing.csv").exists());
}

#[tokio::test]
async fn preview_rejects_old_schema_without_upgrading() {
    let root = tempdir().unwrap();
    let root = root.path();
    let live = root.join("private-collection");
    fs::create_dir(&live).unwrap();
    let db = live.join("caskhead.sqlite3");
    let mut connection = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&db)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    sqlx::raw_sql(include_str!("../fixtures/storage-v1.sql"))
        .execute(&mut connection)
        .await
        .unwrap();
    connection.close().await.unwrap();
    let before = tree(&live);
    let contents = format!("{HEADER}{ROW}");
    fs::write(root.join("private-input.csv"), &contents).unwrap();
    failed(
        root,
        &run(
            root,
            &live,
            &["import", "private-input.csv", "--preview", "--json"],
        ),
        1,
    );
    assert_eq!(tree(&live), before);
    assert_eq!(
        fs::read(root.join("private-input.csv")).unwrap(),
        contents.as_bytes()
    );
}
