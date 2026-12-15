//! #7/#17 (F01/F04/F17): confirmed sealed entry through the real CLI.

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use caskhead::{
    application::{
        BottleChange, ReleaseChange, bottle, bottle_revision, change_bottle, change_release,
        create_bottle, create_release, export_json, release,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleStatus, Price, ReleaseDetails, ReleaseId,
    },
    storage,
};
use serde::Deserialize;
use serde_json::Value;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use tempfile::tempdir;

const DATABASE: &str = "caskhead.sqlite3";
const ACTIVE: &str = "a1a1a1a1-a1a1-a1a1-a1a1-a1a1a1a1a1a1";
const ARCHIVED: &str = "b2b2b2b2-b2b2-b2b2-b2b2-b2b2b2b2b2b2";
const MISSING: &str = "c3c3c3c3-c3c3-c3c3-c3c3-c3c3c3c3c3c3";

fn command(root: &Path, live: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    command
        .current_dir(root)
        .env("CASKHEAD_DATA_DIR", live)
        .env("TMPDIR", root)
        .args(["collection", "add"]);
    command
}

fn run(root: &Path, live: &Path, args: &[&str]) -> Output {
    command(root, live).args(args).output().unwrap()
}

fn uuid(id: [u8; 16]) -> String {
    let hex = format!("{:032x}", u128::from_be_bytes(id));
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn uuid_bytes(value: &str) -> [u8; 16] {
    let bytes = u128::from_str_radix(&value.replace('-', ""), 16)
        .unwrap()
        .to_be_bytes();
    assert_eq!(value, uuid(bytes), "expected lowercase hyphenated UUID");
    bytes
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Added {
    bottle_id: String,
    release_id: String,
}

fn assert_success(output: &Output) {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

fn assert_rejected(root: &Path, output: &Output, code: i32, args: &[&str]) {
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
    let diagnostic = std::str::from_utf8(&output.stderr).unwrap();
    assert!(!diagnostic.trim().is_empty(), "{args:?}");
    for private in [
        root.to_str().unwrap(),
        "private-",
        "2023-02-29",
        "4294967296",
        "9223372036854775808",
        "ZZZ",
        ACTIVE,
        ARCHIVED,
        MISSING,
    ] {
        assert!(
            !diagnostic.contains(private),
            "disclosed {private:?}: {diagnostic}"
        );
    }
}

async fn snapshot(live: &Path) -> Value {
    let pool = storage::open_current_read_only(live).await.unwrap();
    let mut json = Vec::new();
    export_json(&pool, &mut json).await.unwrap();
    pool.close().await;
    // Compare stored records, including history, not the export's timestamp.
    serde_json::from_slice::<Value>(&json).unwrap()["entities"].take()
}

#[tokio::test]
async fn cli_add_reopens_two_full_sealed_purchases_with_independent_history() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let live = root.join("private-collection");
    storage::open(&live).await.unwrap().close().await;
    let name = "Synthetic Cairn Rye";
    let brand = "Synthetic Cairn";
    let first_place = "Synthetic shelf A – upper";
    let second_place = "Synthetic shelf B";
    let first_output = run(
        root,
        &live,
        &[
            "--name",
            name,
            "--brand",
            brand,
            "--capacity-ml",
            "750",
            "--location",
            first_place,
            "--purchase-date",
            "2024-02-29",
            "--cost-minor",
            "9007199254740993",
            "--currency",
            "USD",
            "--yes",
            "--json",
        ],
    );
    assert_success(&first_output);
    // Serde can deserialize a struct from a JSON array as well as an object.
    assert_eq!(first_output.stdout.trim_ascii_start().first(), Some(&b'{'));
    let ids: Added = serde_json::from_slice(&first_output.stdout).unwrap();
    let first_id = BottleId(uuid_bytes(&ids.bottle_id));
    let release_id = ReleaseId(uuid_bytes(&ids.release_id));
    assert_ne!(first_id.0, release_id.0);

    let pool = storage::open(&live).await.unwrap();
    let created = release(&pool, release_id).await.unwrap();
    let details = ReleaseDetails {
        name: name.into(),
        brand: Some(brand.into()),
        ..Default::default()
    };
    assert_eq!(created.details, details);
    assert_eq!(created.revision, 1);
    assert!(!created.archived);
    // Exercise a reviewed revision other than the creation default.
    let edited = ReleaseDetails {
        name: "Reviewed synthetic rye".into(),
        ..details
    };
    let reviewed = change_release(&pool, release_id, 1, ReleaseChange::Edit(&edited))
        .await
        .unwrap();
    pool.close().await;

    // Review through the same JSON search a CLI user relies on, then pass
    // those exact strings back to add. The bottle is still at revision one.
    let search = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .current_dir(root)
        .env("CASKHEAD_DATA_DIR", &live)
        .args(["collection", "search", &edited.name, "--json"])
        .output()
        .unwrap();
    assert_success(&search);
    let page: Value = serde_json::from_slice(&search.stdout).unwrap();
    let [selection] = page["items"].as_array().unwrap().as_slice() else {
        panic!("expected exactly one matching purchase: {page}");
    };
    assert_eq!(selection["bottle_id"], ids.bottle_id);
    assert_eq!(selection["release_id"], ids.release_id);
    assert_eq!(selection["release_archived"], false);
    assert_eq!(selection["release_revision"], reviewed.revision.to_string());

    let ignored = root.join("private-ignored-data-dir");
    let second_output = command(root, &ignored)
        .arg("--data-dir")
        .arg(&live)
        .args([
            "--release-id",
            selection["release_id"].as_str().unwrap(),
            "--release-revision",
            selection["release_revision"].as_str().unwrap(),
            "--capacity-ml",
            "700",
            "--location",
            second_place,
            "--purchase-date",
            "2025-01-02",
            "--cost-minor",
            "0",
            "--currency",
            "JPY",
            "--yes",
        ])
        .output()
        .unwrap();
    assert_success(&second_output);
    assert!(!ignored.exists());

    let pool = storage::open(&live).await.unwrap();
    assert_eq!(release(&pool, release_id).await.unwrap(), reviewed);
    let releases: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(releases, 1, "the second purchase must reuse the release");
    let others: Vec<Vec<u8>> = sqlx::query_scalar("SELECT id FROM bottle WHERE id <> ?")
        .bind(first_id.0.as_slice())
        .fetch_all(&pool)
        .await
        .unwrap();
    let [second_id] = others.as_slice() else {
        panic!("expected exactly one other bottle: {others:?}");
    };
    let second_id = BottleId(second_id.as_slice().try_into().unwrap());
    let text = std::str::from_utf8(&second_output.stdout).unwrap();
    assert!(text.contains(&uuid(second_id.0)), "{text:?}");
    assert!(text.contains(&ids.release_id), "{text:?}");

    let first = bottle(&pool, first_id).await.unwrap();
    let second = bottle(&pool, second_id).await.unwrap();
    for (saved, capacity, date, price, currency, location) in [
        (
            &first,
            750,
            "2024-02-29",
            9_007_199_254_740_993,
            "USD",
            first_place,
        ),
        (&second, 700, "2025-01-02", 0, "JPY", second_place),
    ] {
        assert_eq!(saved.release_id, release_id);
        assert_eq!(saved.revision, 1);
        assert!(!saved.archived);
        assert_eq!(
            saved.contents,
            BottleContents::new(capacity, capacity, BottleStatus::Sealed).unwrap()
        );
        assert_eq!(
            saved.acquisition,
            Acquisition {
                purchase_date: Some(date.into()),
                cost: Some(Price {
                    minor: price,
                    currency: currency.into()
                }),
                location: Some(location.into()),
            }
        );
    }
    let opened = change_bottle(&pool, first_id, 1, BottleChange::Open)
        .await
        .unwrap();
    assert_eq!(bottle(&pool, second_id).await.unwrap(), second);
    let cleared = change_bottle(
        &pool,
        second_id,
        1,
        BottleChange::Acquisition(Acquisition::default()),
    )
    .await
    .unwrap();
    pool.close().await;

    let pool = storage::open_current_read_only(&live).await.unwrap();
    assert_eq!(bottle(&pool, first_id).await.unwrap(), opened);
    assert_eq!(bottle(&pool, second_id).await.unwrap(), cleared);
    assert_eq!(bottle_revision(&pool, first_id, 1).await.unwrap(), first);
    assert_eq!(bottle_revision(&pool, second_id, 1).await.unwrap(), second);
    let history_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(history_rows, 2);
    pool.close().await;
}

#[tokio::test]
async fn cli_add_rejects_invalid_arguments_and_drafts_without_inserting_either_record() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let live = root.join("private-collection");
    storage::open(&live).await.unwrap().close().await;
    let before = snapshot(&live).await;

    let long_location = format!("private-{}", "é".repeat(257));
    for args in [
        &["--name", "private-name", "--capacity-ml", "750"][..],
        &["--capacity-ml", "750", "--yes"],
        &["--name", "private-name", "--yes"],
        &["--name", "private-name", "--capacity-ml", "0", "--yes"],
        &[
            "--name",
            "private-name",
            "--capacity-ml",
            "4294967296",
            "--yes",
        ],
        &["--release-revision", "1", "--capacity-ml", "750", "--yes"],
    ] {
        assert_rejected(root, &run(root, &live, args), 2, args);
        assert_eq!(snapshot(&live).await, before, "{args:?}");
    }
    for extra in [
        &["--brand", " "][..],
        &["--location", &long_location],
        &["--purchase-date", "2023-02-29"],
        &["--cost-minor", "4000"],
        &["--currency", "USD"],
        &["--cost-minor", "4000", "--currency", "ZZZ"],
        &["--cost-minor", "-1", "--currency", "USD"],
        &["--cost-minor", "9223372036854775808", "--currency", "USD"],
        &["--release-revision", "1"],
        &["--private-unknown-option"],
    ] {
        let mut args = vec![
            "--name",
            "private-name",
            "--capacity-ml",
            "750",
            "--yes",
            "--json",
        ];
        args.extend_from_slice(extra);
        assert_rejected(root, &run(root, &live, &args), 2, &args);
        assert_eq!(snapshot(&live).await, before, "{args:?}");
    }
}

#[tokio::test]
async fn cli_add_rejects_bad_release_selections_without_changing_existing_rows() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let live = root.join("private-collection");
    let pool = storage::open(&live).await.unwrap();
    let details = ReleaseDetails {
        name: "private-fixture release".into(),
        ..Default::default()
    };
    let active_id = ReleaseId(uuid_bytes(ACTIVE));
    let archived_id = ReleaseId(uuid_bytes(ARCHIVED));
    for id in [active_id, archived_id] {
        create_release(&pool, id, &details).await.unwrap();
    }
    let existing_id = BottleId([0x65; 16]);
    create_bottle(
        &pool,
        existing_id,
        active_id,
        BottleContents::new(700, 700, BottleStatus::Sealed).unwrap(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    change_bottle(&pool, existing_id, 1, BottleChange::Open)
        .await
        .unwrap();
    let edited = ReleaseDetails {
        name: "private-reviewed fixture".into(),
        ..details
    };
    let active = change_release(&pool, active_id, 1, ReleaseChange::Edit(&edited))
        .await
        .unwrap();
    let archived = change_release(&pool, archived_id, 1, ReleaseChange::Archive)
        .await
        .unwrap();
    pool.close().await;
    let current = active.revision.to_string();
    let retired = archived.revision.to_string();
    let before = snapshot(&live).await;

    for (id, revision, extra) in [
        ("private-malformed-uuid", current.as_str(), &[][..]),
        (MISSING, current.as_str(), &[]),
        (ACTIVE, "0", &[]),
        (ACTIVE, "1", &[]),        // Stale but still active.
        (ARCHIVED, &retired, &[]), // Exact current revision, but archived.
        (ACTIVE, &current, &["--brand", "private-unexpected-brand"]),
        (ACTIVE, &current, &["--name", "private-unexpected-name"]),
    ] {
        let mut args = vec![
            "--release-id",
            id,
            "--release-revision",
            revision,
            "--capacity-ml",
            "750",
            "--yes",
            "--json",
        ];
        args.extend_from_slice(extra);
        assert_rejected(root, &run(root, &live, &args), 2, &args);
        assert_eq!(snapshot(&live).await, before, "{args:?}");
    }
    let unreviewed = ["--release-id", ACTIVE, "--capacity-ml", "750", "--yes"];
    assert_rejected(root, &run(root, &live, &unreviewed), 2, &unreviewed);
    assert_eq!(snapshot(&live).await, before);
}

#[tokio::test]
async fn cli_add_requires_an_existing_current_database_without_creating_or_upgrading_it() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let live = root.join("private-collection");
    let args = [
        "--name",
        "private-name",
        "--capacity-ml",
        "750",
        "--yes",
        "--json",
    ];
    assert_rejected(root, &run(root, &live, &args), 1, &args);
    assert!(!live.exists());

    fs::create_dir(&live).unwrap();
    assert_rejected(root, &run(root, &live, &args), 1, &args);
    assert_eq!(fs::read_dir(&live).unwrap().count(), 0);

    let database = live.join(DATABASE);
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
    assert_rejected(root, &run(root, &live, &args), 1, &args);
    assert_eq!(fs::read(&database).unwrap(), before);
    assert_eq!(fs::read_dir(&live).unwrap().count(), 1);
}
