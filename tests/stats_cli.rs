//! F10/F17 (#12, #17): aggregate-only collection statistics at the binary boundary.
use std::{fs, path::Path, process::Command};

use caskhead::{
    application::analytics::{AnalyticsSnapshot, analytics_snapshot},
    storage,
};
use serde_json::{Value, json};

// Three purchases from one retired release, one with known zero proof and cost,
// one with unknown values, and an archived purchase with its own category and note.
const MIXED: &str = "
    INSERT INTO distillery (id, name) VALUES
        (x'123456789ABC4DEF8ABCDEF012345678', 'Test Still' || char(13) || 'House');
    INSERT INTO release (id, distillery_id, name, brand, type, abv_bp, notes, archive_at) VALUES
        (unhex(printf('%032x', 1)), x'123456789ABC4DEF8ABCDEF012345678',
         'private-release-name', 'private-brand', 'Test Malt' || char(10,27) || '[31mGroup',
         4321, 'private-release-notes', '2024-02-03'),
        (unhex(printf('%032x', 2)), NULL, 'private-zero-release', NULL, 'Zero proof', 0, NULL, NULL),
        (unhex(printf('%032x', 3)), NULL, 'private-unknown-release', NULL, NULL, NULL, NULL, NULL),
        (unhex(printf('%032x', 4)), NULL, 'private-archived-release', NULL, 'Archived category',
         9999, NULL, NULL);
    INSERT INTO bottle (id, release_id, purchase_date, cost_minor, currency, capacity_ml,
                        remaining_ml, status, location) VALUES
        (unhex(printf('%032x', 11)), unhex(printf('%032x', 1)), '2024-01-07',
         9223372036854775807, 'USD', 750, 750, 'sealed', 'private-location'),
        (unhex(printf('%032x', 12)), unhex(printf('%032x', 1)), NULL,
         9223372036854775807, 'USD', 750, 300, 'opened', NULL),
        (unhex(printf('%032x', 13)), unhex(printf('%032x', 1)), NULL,
         314159265, 'USD', 750, 0, 'finished', NULL),
        (unhex(printf('%032x', 14)), unhex(printf('%032x', 2)), NULL,
         0, 'EUR', 750, 750, 'sealed', NULL),
        (unhex(printf('%032x', 15)), unhex(printf('%032x', 3)), NULL,
         NULL, NULL, 750, 300, 'opened', NULL),
        (unhex(printf('%032x', 16)), unhex(printf('%032x', 4)), NULL,
         7654321, 'GBP', 750, 750, 'sealed', NULL);
    INSERT INTO tasting (id, bottle_id, date, rating, nose, palate, finish, notes) VALUES
        (unhex(printf('%032x', 21)), unhex(printf('%032x', 11)), '2024-03-09', 0,
         'private-nose', 'private-palate', 'private-finish', 'private-observations'),
        (unhex(printf('%032x', 22)), unhex(printf('%032x', 11)), '2024-03-09', NULL,
         NULL, NULL, NULL, NULL),
        (unhex(printf('%032x', 23)), unhex(printf('%032x', 13)), '2024-03-09', 100,
         NULL, NULL, NULL, NULL),
        (unhex(printf('%032x', 24)), unhex(printf('%032x', 16)), '2024-03-09', 51,
         NULL, NULL, NULL, NULL);
    INSERT INTO tasting_tag (tasting_id, tag) VALUES
        (unhex(printf('%032x', 21)), 'oak'),
        (unhex(printf('%032x', 23)), 'oak'),
        (unhex(printf('%032x', 23)), 'clove' || char(7) || 'spice'),
        (unhex(printf('%032x', 24)), 'archived flavor');
    UPDATE bottle SET archive_at = '2024-03-10', revision = 2
        WHERE id = unhex(printf('%032x', 16));";

fn stats(dir: &Path, as_json: bool) -> String {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_caskhead"));
    cmd.env_remove("CASKHEAD_DATA_DIR")
        .arg("--data-dir")
        .arg(dir)
        .args(["collection", "stats"]);
    if as_json {
        cmd.arg("--json");
    }
    let output = cmd.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.ends_with('\n'), "{stdout:?}");
    stdout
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

fn assert_json(stdout: &str, snapshot: &AnalyticsSnapshot) -> Value {
    let AnalyticsSnapshot {
        inventory,
        catalog,
        tastings,
        ..
    } = snapshot;
    let costs: Vec<_> = inventory
        .costs
        .iter()
        .map(|row| {
            json!({
                "currency": row.currency,
                "known_purchases": row.known_purchases,
                "total_minor": row.total_minor.to_string(),
            })
        })
        .collect();
    let categories: Vec<_> = catalog
        .categories
        .top
        .iter()
        .map(|row| {
            json!({
                "category": row.category,
                "bottle_count": row.bottle_count,
            })
        })
        .collect();
    let distilleries: Vec<_> = catalog
        .distilleries
        .top
        .iter()
        .map(|row| {
            json!({
                "id": uuid(row.id),
                "name": row.name,
                "bottle_count": row.bottle_count,
            })
        })
        .collect();
    let flavors: Vec<_> = tastings
        .top_flavors
        .iter()
        .map(|row| {
            json!({
                "tag": row.tag,
                "note_count": row.note_count,
            })
        })
        .collect();
    let parsed: Value = serde_json::from_str(stdout).unwrap();
    // Compare objects, not their formatting or member order. Exact equality also
    // rejects accidentally exposed fields at any level (especially `recent`).
    assert_eq!(
        parsed,
        json!({
            "inventory": {
                "sealed": inventory.sealed,
                "opened": inventory.opened,
                "finished": inventory.finished,
                "unknown_cost": inventory.unknown_cost,
                "costs": costs,
                "known_abv": inventory.known_abv,
                "unknown_abv": inventory.unknown_abv,
                "total_proof_hundredths": inventory.total_proof_hundredths.to_string(),
            },
            "catalog": {
                "categories": {
                    "top": categories,
                    "remaining_bottles": catalog.categories.remaining_bottles,
                    "unknown_bottles": catalog.categories.unknown_bottles,
                },
                "distilleries": {
                    "top": distilleries,
                    "remaining_bottles": catalog.distilleries.remaining_bottles,
                    "unknown_bottles": catalog.distilleries.unknown_bottles,
                },
            },
            "tastings": {
                "note_count": tastings.note_count,
                "unrated_count": tastings.unrated_count,
                "rating_histogram": tastings.rating_histogram.as_slice(),
                "untagged_count": tastings.untagged_count,
                "top_flavors": flavors,
                "remaining_flavor_occurrences": tastings.remaining_flavor_occurrences,
            },
        })
    );
    parsed
}

#[tokio::test]
async fn empty_collection_reports_explicit_zeroes_and_empty_groups() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let snapshot = analytics_snapshot(&pool).await.unwrap();
    let report = assert_json(&stats(dir.path(), true), &snapshot);
    assert_eq!(report["inventory"]["sealed"], 0);
    assert_eq!(report["inventory"]["costs"], json!([]));
    assert_eq!(report["inventory"]["total_proof_hundredths"], "0");
    assert_eq!(report["tastings"]["rating_histogram"], json!(vec![0; 101]));

    let text = stats(dir.path(), false);
    assert!(!text.trim().is_empty());
    assert!(serde_json::from_str::<Value>(&text).is_err());
    pool.close().await;
}

#[tokio::test]
async fn mixed_collection_matches_snapshot_without_leaking_private_details() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(MIXED).execute(&pool).await.unwrap();
    let snapshot = analytics_snapshot(&pool).await.unwrap();
    // Hold the writer open to exercise committed WAL reads, not just the main file.
    let db = dir.path().join("caskhead.sqlite3");
    let wal = dir.path().join("caskhead.sqlite3-wal");
    let db_before = fs::read(&db).unwrap();
    let wal_before = fs::read(&wal).unwrap();

    let stdout = stats(dir.path(), true);
    let actual = assert_json(&stdout, &snapshot);
    let inventory = &actual["inventory"];
    assert_eq!(
        inventory["costs"],
        json!([
            {"currency": "EUR", "known_purchases": 1, "total_minor": "0"},
            {"currency": "USD", "known_purchases": 3, "total_minor": "18446744074023710879"},
        ])
    );
    assert_eq!(inventory["unknown_cost"], 1);
    assert_eq!(inventory["known_abv"], 4);
    assert_eq!(inventory["unknown_abv"], 1);
    assert_eq!(inventory["total_proof_hundredths"], "25926");
    assert_eq!(inventory["sealed"], 2); // The archived sealed purchase does not count.
    let catalog = &actual["catalog"];
    assert_eq!(
        catalog["categories"]["top"][0]["category"],
        "Test Malt\n\x1b[31mGroup"
    );
    assert_eq!(
        catalog["distilleries"]["top"],
        json!([
            {"id": "12345678-9abc-4def-8abc-def012345678", "name": "Test Still\rHouse", "bottle_count": 3},
        ])
    );
    let tastings = &actual["tastings"];
    assert_eq!(tastings["note_count"], 3);
    assert_eq!(tastings["unrated_count"], 1);
    assert_eq!(tastings["untagged_count"], 1);
    let mut histogram = vec![0; 101];
    histogram[0] = 1;
    histogram[100] = 1;
    assert_eq!(tastings["rating_histogram"], json!(histogram));
    assert_eq!(tastings["top_flavors"][1]["tag"], "clove\x07spice");

    let text = stats(dir.path(), false);
    let lower = text.to_ascii_lowercase();
    for label in [
        "sealed", "opened", "finished", "usd", "eur", "proof", "oak", "rating",
    ] {
        assert!(lower.contains(label), "missing {label:?} in {text:?}");
    }
    assert!(
        lower.contains("unknown") || lower.contains("missing"),
        "{text:?}"
    );
    assert!(
        text.replace([',', '_', '\u{2009}', '\u{202f}'], "")
            .contains("18446744074023710879"),
        "missing exact USD total in {text:?}"
    );
    // Keep the ordering, punctuation and escape spelling flexible.
    for (prefix, suffix) in [
        ("Test Malt", "Group"),
        ("Test Still", "House"),
        ("clove", "spice"),
    ] {
        assert!(
            text.lines()
                .any(|line| line.contains(prefix) && line.contains(suffix)),
            "{text:?}"
        );
    }
    assert!(
        text.lines()
            .all(|line| !line.contains(['\x1b', '\r', '\x07'])),
        "{text:?}"
    );
    for output in [&stdout, &text] {
        for private in [
            "private-",
            "2024-01-07",
            "2024-03-09",
            "9223372036854775807",
            "314159265",
            "7654321",
            "GBP",
            "Archived category",
            "archived flavor",
        ] {
            assert!(
                !output.contains(private),
                "leaked {private:?} in {output:?}"
            );
        }
        for entry in &snapshot.recent {
            assert!(!output.contains(&uuid(entry.bottle_id.0)), "{output:?}");
        }
    }
    assert_eq!(fs::read(db).unwrap(), db_before);
    assert_eq!(fs::read(wal).unwrap(), wal_before);
    pool.close().await;
}
