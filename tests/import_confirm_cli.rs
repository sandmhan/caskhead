//! Partial #15 (F14/F17): confirmed CSV import at the binary boundary.
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
};

use caskhead::{
    application::{CsvMode, export_csv},
    domain::CollectionQuery,
    storage,
};
use serde_json::{Value, json};
use tempfile::{Builder, TempDir};

const HEADER: &str = "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes";
const INPUT: &str = "private-input.csv";
const LIVE: &str = "private-collection";
const DATABASE: &str = "caskhead.sqlite3";
const ROW: [&str; 20] = [
    "ad4521e0-b612-4eb7-9585-000000000001",
    "ad4521e0-b612-4eb7-9585-000000000002",
    "private-brand",
    "=private-release, \"Reserve\"",
    "private-type",
    "",
    "",
    "",
    "12",
    "40.05",
    "001",
    "750",
    "300",
    "opened",
    "2024-02-29",
    "4999",
    "USD",
    "@private-shelf",
    r#"["private-gift"]"#,
    "private-note\r\nsecond line",
];

fn private_root() -> TempDir {
    Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap()
}

fn csv(rows: &[[&str; 20]]) -> Vec<u8> {
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    writer.write_record(HEADER.split(',')).unwrap();
    for row in rows {
        writer.write_record(row).unwrap();
    }
    writer.into_inner().unwrap()
}

fn run(root: &Path, data_dir: &str, args: &[&str]) -> Output {
    let input = root.join(INPUT);
    let before = fs::read(&input).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .current_dir(root)
        .env("CASKHEAD_DATA_DIR", root.join(data_dir))
        .env("TMPDIR", root)
        .args(["import", INPUT, "--yes", "--duplicates"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(fs::read(&input).unwrap(), before);
    for stream in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(stream);
        let folded = text.to_ascii_lowercase();
        for private in [
            root.to_str().unwrap(),
            "private-",
            "ad4521e0",
            "2024-02-29",
            "4999",
            "5999",
        ] {
            assert!(
                !folded.contains(&private.to_ascii_lowercase()),
                "import output disclosed a private path, cell value, or ID: {text}"
            );
        }
    }
    output
}

fn assert_failed(output: Output, code: i32) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert!(!output.stderr.is_empty(), "{output:?}");
}

fn assert_json_success(output: Output, expected: Value) {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        expected
    );
}

async fn assert_reopened(live: &Path, expected: &[[&str; 20]], releases: i64) -> (i64, i64, i64) {
    // Do not use the serving opener here: a missing DB must not be recreated.
    let pool = storage::open_current_read_only(live).await.unwrap();
    let mut actual = Vec::new();
    export_csv(
        &pool,
        &CollectionQuery::default(),
        CsvMode::Raw,
        &mut actual,
    )
    .await
    .unwrap();
    assert_eq!(actual, csv(expected));
    // Export alone would miss orphan releases, archived rows and edits that
    // only change revision/history rather than the visible CSV values.
    let (release_count, bottle_count, history_count, release_revs, bottle_revs): (
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM release),
                (SELECT count(*) FROM bottle),
                (SELECT count(*) FROM bottle_history),
                (SELECT coalesce(sum(revision), 0) FROM release),
                (SELECT coalesce(sum(revision), 0) FROM bottle)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (release_count, bottle_count),
        (releases, expected.len() as i64)
    );
    pool.close().await;
    (history_count, release_revs, bottle_revs)
}

#[tokio::test]
async fn confirm_persists_raw_fields_and_reimports_never_replace_an_existing_bottle() {
    let temp = private_root();
    let root = temp.path();
    let live = root.join(LIVE);
    storage::open(&live).await.unwrap().close().await;
    fs::write(root.join(INPUT), csv(&[ROW])).unwrap();

    let ignored = "private-ignored";
    assert_json_success(
        run(root, ignored, &["reject", "--json", "--data-dir", LIVE]),
        json!({"inserted": 1, "skipped": 0}),
    );
    assert!(!root.join(ignored).exists());
    let revisions = assert_reopened(&live, &[ROW], 1).await;

    assert_failed(run(root, LIVE, &["reject", "--json"]), 2);
    assert_eq!(assert_reopened(&live, &[ROW], 1).await, revisions);

    // A valid duplicate with changed bottle fields must be skipped, not merged.
    let mut duplicate = ROW;
    duplicate[12] = "200";
    duplicate[15] = "5999";
    duplicate[17] = "private-other-shelf";
    duplicate[18] = r#"["private-other-tag"]"#;
    fs::write(root.join(INPUT), csv(&[duplicate])).unwrap();
    assert_json_success(
        run(root, LIVE, &["skip", "--json"]),
        json!({"inserted": 0, "skipped": 1}),
    );
    assert_eq!(assert_reopened(&live, &[ROW], 1).await, revisions);

    let text = run(root, LIVE, &["skip"]);
    assert_eq!(text.status.code(), Some(0), "{text:?}");
    assert!(
        !text.stdout.is_empty() && text.stderr.is_empty(),
        "{text:?}"
    );
    assert_eq!(assert_reopened(&live, &[ROW], 1).await, revisions);
}

#[tokio::test]
async fn a_later_invalid_row_prevents_any_insert_under_either_duplicate_policy() {
    let temp = private_root();
    let root = temp.path();
    let live = root.join(LIVE);
    storage::open(&live).await.unwrap().close().await;
    let mut invalid = ROW;
    invalid[0] = "ad4521e0-b612-4eb7-9585-000000000003";
    invalid[1] = "ad4521e0-b612-4eb7-9585-000000000004";
    invalid[12] = "private-invalid-volume";
    fs::write(root.join(INPUT), csv(&[ROW, invalid])).unwrap();

    for policy in ["reject", "skip"] {
        assert_failed(run(root, LIVE, &[policy, "--json"]), 2);
        assert_eq!(assert_reopened(&live, &[], 0).await, (0, 0, 0));
    }
}

#[test]
fn confirm_never_initializes_a_missing_database() {
    let temp = private_root();
    let root = temp.path();
    let live = root.join(LIVE);
    fs::write(root.join(INPUT), csv(&[ROW])).unwrap();

    assert_failed(run(root, LIVE, &["reject", "--json"]), 1);
    assert!(!live.exists());
    fs::create_dir(&live).unwrap();
    assert_failed(run(root, LIVE, &["skip"]), 1);
    assert_eq!(fs::read_dir(live).unwrap().count(), 0);
}

#[tokio::test]
async fn confirm_refuses_schema_drift_even_with_current_version() {
    let temp = private_root();
    let root = temp.path();
    let live = root.join(LIVE);
    let database = live.join(DATABASE);
    let pool = storage::open(&live).await.unwrap();
    sqlx::query("CREATE INDEX unexpected_import_index ON bottle(location)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    let before = fs::read(&database).unwrap();
    fs::write(root.join(INPUT), csv(&[ROW])).unwrap();

    assert_failed(run(root, LIVE, &["reject", "--json"]), 1);
    assert_eq!(fs::read(database).unwrap(), before);
    // A read-only preflight may leave coordination files, but no WAL payload.
    let wal = live.join("caskhead.sqlite3-wal");
    if wal.exists() {
        assert!(fs::read(wal).unwrap().is_empty());
    }
}
