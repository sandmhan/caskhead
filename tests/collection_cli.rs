//! Exercise read-only collection browsing through the actual binary.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use caskhead::{
    application::{
        BottleChange, change_bottle, collection, create_bottle, create_release,
        create_release_with_bottle,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleMetadata, BottleStatus, CollectionQuery,
        CollectionSort, Price, ReleaseDetails, ReleaseId,
    },
    storage,
};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tempfile::TempDir;

const TERM: &str = "50%_";
const SHELF: &str = "private-shelf";
const NOTES: &str = "private-notes";
const COST: i64 = 123_456_789;

fn id(n: u8) -> [u8; 16] {
    (0x8816a803_f80e_46b1_8b70_f45356a22100_u128 + u128::from(n)).to_be_bytes()
}

fn uuid(bytes: [u8; 16]) -> String {
    let hex = format!("{:032x}", u128::from_be_bytes(bytes));
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

async fn setup() -> (TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    for (n, name, brand, kind) in [
        (20, "Oak 50%_ Café", Some("Example \"House\""), Some("Rye")),
        (21, "ash", Some("O'Brien 50%_"), Some("Malt")),
        // This would match if the CLI treated '%' and '_' as wildcards.
        (22, "Beech 5000", None, None),
    ] {
        create_release(
            &pool,
            ReleaseId(id(n)),
            &ReleaseDetails {
                name: name.into(),
                brand: brand.map(String::from),
                kind: kind.map(String::from),
                notes: Some(NOTES.into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }
    use BottleStatus::{Finished, Opened, Sealed};
    let gift = BottleMetadata::new(vec!["Gift".into()], vec![]).unwrap();
    for (n, release, shelf, remaining, status, date) in [
        (1, 20, SHELF, 400, Opened, Some("2025-01-01")),
        (2, 20, SHELF, 200, Opened, Some("2025-01-03")),
        (3, 20, "private-other-shelf", 100, Opened, None),
        (4, 20, SHELF, 90, Opened, None),
        (5, 20, SHELF, 750, Sealed, None),
        (6, 20, SHELF, 80, Opened, None),
        (7, 21, SHELF, 70, Opened, Some("2025-01-03")),
        (8, 22, SHELF, 0, Finished, None),
        (9, 20, SHELF, 0, Finished, None),
    ] {
        let bottle = BottleId(id(n));
        let capacity = if n == 7 { 500 } else { 750 };
        create_bottle(
            &pool,
            bottle,
            ReleaseId(id(release)),
            BottleContents::new(capacity, remaining, status).unwrap(),
            Acquisition {
                location: Some(shelf.into()),
                purchase_date: date.map(String::from),
                cost: Some(Price {
                    minor: COST,
                    currency: "USD".into(),
                }),
            },
        )
        .await
        .unwrap();
        change_bottle(&pool, bottle, 1, BottleChange::Metadata(gift.clone()))
            .await
            .unwrap();
    }
    // Decoys each fail one of the combined type, status, location or current-tag filters.
    change_bottle(
        &pool,
        BottleId(id(4)),
        2,
        BottleChange::Metadata(Default::default()),
    )
    .await
    .unwrap();
    change_bottle(&pool, BottleId(id(6)), 2, BottleChange::Archive)
        .await
        .unwrap();
    (dir, pool)
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .env_remove("CASKHEAD_DATA_DIR")
        .arg("--data-dir")
        .arg(dir)
        .arg("collection")
        .args(args)
        .output()
        .unwrap()
}

fn success(dir: &Path, args: &[&str]) -> String {
    let output = run(dir, args);
    assert!(output.status.success(), "{args:?}: {output:?}");
    assert!(output.stderr.is_empty(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn status_label(status: BottleStatus) -> &'static str {
    match status {
        BottleStatus::Sealed => "sealed",
        BottleStatus::Opened => "opened",
        BottleStatus::Finished => "finished",
    }
}

async fn assert_json(
    dir: &Path,
    pool: &SqlitePool,
    args: &[&str],
    query: &CollectionQuery,
) -> Value {
    let expected = collection(pool, query).await.unwrap();
    let items: Vec<_> = expected
        .items
        .iter()
        .map(|row| {
            let bottle = &row.bottle;
            json!({
                "bottle_id": uuid(bottle.id.0),
                "release_id": uuid(bottle.release_id.0),
                "release_revision": row.release_revision.to_string(),
                "release_archived": row.release_archived,
                "name": row.name,
                "brand": row.brand,
                "kind": row.kind,
                "status": status_label(bottle.contents.status()),
                "capacity_ml": bottle.contents.capacity_ml(),
                "remaining_ml": bottle.contents.remaining_ml(),
                "archived": bottle.archived,
            })
        })
        .collect();
    let args = [args, &["--json"]].concat();
    let text = success(dir, &args);
    let actual: Value = serde_json::from_str(&text).unwrap_or_else(|err| panic!("{err}: {text}"));
    assert_eq!(
        actual,
        json!({
            "page": query.page,
            "page_size": query.page_size,
            "has_more": expected.has_more,
            "items": items,
        }),
        "{args:?}"
    );
    actual
}

#[tokio::test]
async fn list_and_search_use_application_defaults_and_literal_matching() {
    let (dir, pool) = setup().await;
    let path = dir.path();
    let db = path.join("caskhead.sqlite3");
    let wal = path.join("caskhead.sqlite3-wal");
    // Keep the writer pool open so the CLI is also reading committed WAL rows.
    let db_before = fs::read(&db).unwrap();
    let wal_before = fs::read(&wal).unwrap();

    for args in [&["list"][..], &["search", TERM], &["search", "o'BRIEN"]] {
        let query = CollectionQuery {
            search: args.get(1).copied().unwrap_or_default().into(),
            ..Default::default()
        };
        let page = assert_json(path, &pool, args, &query).await;
        let expected_count = match args {
            ["list"] => 8,
            ["search", TERM] => 7,
            _ => 1,
        };
        assert_eq!(page["items"].as_array().unwrap().len(), expected_count);

        let text = success(path, args);
        assert!(serde_json::from_str::<Value>(&text).is_err(), "{text}");
        let lowercase = text.to_ascii_lowercase();
        for row in page["items"].as_array().unwrap() {
            for key in ["name", "bottle_id"] {
                assert!(text.contains(row[key].as_str().unwrap()), "{key}: {text}");
            }
            assert!(
                lowercase.contains(row["status"].as_str().unwrap()),
                "{text}"
            );
        }
        assert!(!text.contains(&uuid(id(6))), "archived bottle: {text}");
        for private in ["private-", &COST.to_string(), "USD"] {
            assert!(
                !text.contains(private),
                "private acquisition or notes: {text}"
            );
        }
    }
    assert_eq!(fs::read(db).unwrap(), db_before);
    assert_eq!(fs::read(wal).unwrap(), wal_before);
    pool.close().await;
}

#[tokio::test]
async fn list_and_search_filter_sort_and_page_before_projecting() {
    let (dir, pool) = setup().await;
    for command in [&["list"][..], &["search", TERM]] {
        let search = command.get(1).copied().unwrap_or_default().to_owned();
        for (sort, flag, status) in [
            (CollectionSort::Name, "name", Some(BottleStatus::Finished)),
            (CollectionSort::Name, "name", Some(BottleStatus::Sealed)),
            (CollectionSort::PurchaseNewest, "purchase-newest", None),
        ] {
            let mut args = [command, &["--page-size", "100", "--sort", flag]].concat();
            if let Some(value) = status {
                args.extend(["--status", status_label(value)]);
            }
            let query = CollectionQuery {
                search: search.clone(),
                sort,
                status,
                page_size: 100,
                ..Default::default()
            };
            assert_json(dir.path(), &pool, &args, &query).await;
        }

        let mut query = CollectionQuery {
            search,
            tag: Some(" GIFT ".into()),
            kind: Some("rYe".into()),
            location: Some("PRIVATE-SHELF".into()),
            status: Some(BottleStatus::Opened),
            sort: CollectionSort::RemainingLeast,
            page_size: 1,
            ..Default::default()
        };
        let filters = [
            "--tag",
            " GIFT ",
            "--type",
            "rYe",
            "--location",
            "PRIVATE-SHELF",
            "--status",
            "opened",
            "--sort",
            "remaining-least",
            "--page-size",
            "1",
        ];
        for (page, include_archived, expected_id, has_more) in [
            (1, false, Some(2), true),
            (2, false, Some(1), false),
            (3, false, None, false),
            (1, true, Some(6), true),
            (2, true, Some(2), true),
            (3, true, Some(1), false),
        ] {
            query.page = page;
            query.include_archived = include_archived;
            let number = page.to_string();
            let mut args = [command, &filters, &["--page", &number]].concat();
            if include_archived {
                args.push("--include-archived");
            }
            let result = assert_json(dir.path(), &pool, &args, &query).await;
            let items = result["items"].as_array().unwrap();
            if let Some(n) = expected_id {
                assert_eq!(items.len(), 1);
                assert_eq!(items[0]["bottle_id"], uuid(id(n)));
                assert_eq!(items[0]["archived"], n == 6);
            } else {
                assert!(items.is_empty(), "{result}");
            }
            assert_eq!(result["has_more"], has_more);
        }
    }
    let query = CollectionQuery {
        search: "%_ no matching label".into(),
        tag: Some("gift".into()),
        ..Default::default()
    };
    let result = assert_json(
        dir.path(),
        &pool,
        &["search", &query.search, "--tag", "gift"],
        &query,
    )
    .await;
    assert_eq!(result["items"], json!([]));
    pool.close().await;
}

#[tokio::test]
async fn text_keeps_a_control_character_label_on_one_line_and_json_round_trips_it() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let name = "Synthetic\n\x1b[31mLabel";
    let bottle = BottleId(id(1));
    create_release_with_bottle(
        &pool,
        ReleaseId(id(20)),
        &ReleaseDetails {
            name: name.into(),
            ..Default::default()
        },
        bottle,
        BottleContents::new(500, 500, BottleStatus::Sealed).unwrap(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    change_bottle(&pool, bottle, 1, BottleChange::Archive)
        .await
        .unwrap();

    let args = ["search", "Synthetic", "--include-archived"];
    let text = success(dir.path(), &args);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text:?}");
    assert!(!text.contains('\x1b'), "{text:?}");
    assert!(lines[1].contains("Synthetic") && lines[1].contains("Label"));
    assert!(lines[1].ends_with("sealed  500/500 mL  [archived]"));
    let query = CollectionQuery {
        search: "Synthetic".into(),
        include_archived: true,
        ..Default::default()
    };
    let report = assert_json(dir.path(), &pool, &args, &query).await;
    assert_eq!(report["items"][0]["name"], name);
    pool.close().await;
}

fn assert_failed(dir: &Path, args: &[&str], code: i32) {
    let output = run(dir, args);
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
    assert!(!output.stderr.is_empty(), "{args:?}: {output:?}");
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains("private-"),
        "{output:?}"
    );
}

#[test]
fn list_and_search_validate_arguments_without_creating_a_collection() {
    let root = tempfile::tempdir().unwrap();
    let missing = root.path().join("private-missing");
    for args in [
        &["search"][..],
        &["search", ""],
        &["search", " \t "],
        &["list", "private-extra"],
    ] {
        assert_failed(&missing, args, 2);
    }
    let oversize_tag = format!("--tag=private-{}", "é".repeat(30));
    let oversize_term = format!("private-{}", "é".repeat(257));
    assert_failed(&missing, &["search", &oversize_term], 2);
    for command in [&["list"][..], &["search", TERM]] {
        for option in [
            "--page=0",
            "--page=4294967296",
            "--page-size=0",
            "--page-size=101",
            "--sort=private-sort",
            "--status=private-status",
            "--type= ",
            "--location= ",
            "--tag=",
            &oversize_tag,
        ] {
            let args = [command, &[option, "--json"]].concat();
            assert_failed(&missing, &args, 2);
        }
        let args = [command, &["--json"]].concat();
        assert_failed(&missing, &args, 1);
        assert!(!missing.exists());
    }
}
