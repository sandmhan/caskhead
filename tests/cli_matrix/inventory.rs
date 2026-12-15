//! F17 (#17): two CLI purchases of one release agree with owner inventory readback.

use std::{path::Path, process::Command};

use caskhead::{
    application::{analytics::analytics_snapshot, collection},
    domain::{BottleStatus, CollectionQuery, CollectionSort, Price},
    storage,
};
use serde_json::{Value, json};

fn run(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .env_remove("CASKHEAD_DATA_DIR")
        .arg("--data-dir")
        .arg(dir)
        .arg("collection")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
    assert!(output.stderr.is_empty(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn run_json(dir: &Path, args: &[&str]) -> Value {
    let stdout = run(dir, &[args, &["--json"]].concat());
    serde_json::from_str(&stdout).expect("expected a single JSON report")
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

#[tokio::test]
async fn cli_inventory_reads_two_purchases_of_one_release() {
    const NAME: &str = "Synthetic Copper Rye";
    const CURRENCY: &str = "USD";
    const FIRST_COST: i64 = 4_250;
    const SECOND_COST: i64 = 5_175;

    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    storage::open(dir).await.unwrap().close().await;

    let first = run_json(
        dir,
        &[
            "add",
            "--yes",
            "--name",
            NAME,
            "--capacity-ml=700",
            "--currency",
            CURRENCY,
            "--cost-minor",
            &FIRST_COST.to_string(),
        ],
    );
    // Review the release via search and pass that exact selection to the second add.
    let review = run_json(dir, &["search", NAME]);
    let [reviewed] = review["items"].as_array().unwrap().as_slice() else {
        panic!("expected one purchase before reuse: {review}");
    };
    assert_eq!(reviewed["bottle_id"], first["bottle_id"]);
    assert_eq!(reviewed["release_id"], first["release_id"]);
    let second = run_json(
        dir,
        &[
            "add",
            "--yes",
            "--capacity-ml=750",
            "--currency",
            CURRENCY,
            "--cost-minor",
            &SECOND_COST.to_string(),
            "--release-id",
            reviewed["release_id"].as_str().unwrap(),
            "--release-revision",
            reviewed["release_revision"].as_str().unwrap(),
        ],
    );
    assert_ne!(first["bottle_id"], second["bottle_id"]);
    assert_eq!(first["release_id"], second["release_id"]);

    let pool = storage::open_current_read_only(dir).await.unwrap();
    let query = CollectionQuery {
        sort: CollectionSort::RemainingLeast,
        ..Default::default()
    };
    let page = collection(&pool, &query).await.unwrap();
    let inventory = analytics_snapshot(&pool).await.unwrap().inventory;
    pool.close().await;
    assert_eq!(page.items.len(), 2);
    assert!(!page.has_more);
    for (row, (added, capacity, minor)) in page
        .items
        .iter()
        .zip([(first, 700, FIRST_COST), (second, 750, SECOND_COST)])
    {
        let saved = &row.bottle;
        assert_eq!(added["bottle_id"], uuid(saved.id.0));
        assert_eq!(added["release_id"], uuid(saved.release_id.0));
        assert_eq!(row.name, NAME);
        assert_eq!(saved.contents.status(), BottleStatus::Sealed);
        assert_eq!(saved.contents.capacity_ml(), capacity);
        assert_eq!(saved.contents.remaining_ml(), capacity);
        assert_eq!(
            saved.acquisition.cost,
            Some(Price {
                minor,
                currency: CURRENCY.into()
            })
        );
    }

    // Compare only the fields that connect these commands to the two purchases.
    for args in [
        &["list", "--sort=remaining-least"][..],
        &["search", NAME, "--sort=remaining-least"],
    ] {
        let report = run_json(dir, args);
        let items = report["items"].as_array().unwrap();
        assert_eq!(items.len(), page.items.len(), "{args:?}");
        let text = run(dir, args);
        for (item, row) in items.iter().zip(&page.items) {
            let saved = &row.bottle;
            let id = uuid(saved.id.0);
            let capacity = saved.contents.capacity_ml();
            assert_eq!(item["bottle_id"], id, "{args:?}");
            assert_eq!(item["release_id"], uuid(saved.release_id.0), "{args:?}");
            assert_eq!(
                item["release_revision"],
                row.release_revision.to_string(),
                "{args:?}"
            );
            assert_eq!(item["name"], row.name, "{args:?}");
            assert_eq!(item["status"], "sealed", "{args:?}");
            assert_eq!(item["capacity_ml"], capacity, "{args:?}");
            assert_eq!(
                item["remaining_ml"],
                saved.contents.remaining_ml(),
                "{args:?}"
            );
            assert!(
                text.lines().any(|line| line.starts_with(&id)
                    && line.contains(&row.name)
                    && line.ends_with(&format!("sealed  {capacity}/{capacity} mL"))),
                "{args:?}: {text}"
            );
        }
    }

    let [cost] = inventory.costs.as_slice() else {
        panic!("expected one currency: {:?}", inventory.costs);
    };
    assert_eq!(inventory.sealed, 2);
    assert_eq!(cost.currency, CURRENCY);
    assert_eq!(cost.known_purchases, 2);
    assert_eq!(
        cost.total_minor,
        u128::try_from(FIRST_COST + SECOND_COST).unwrap()
    );
    let stats = run_json(dir, &["stats"]);
    assert_eq!(stats["inventory"]["sealed"], inventory.sealed);
    assert_eq!(
        stats["inventory"]["costs"],
        json!([{
            "currency": cost.currency,
            "known_purchases": cost.known_purchases,
            "total_minor": cost.total_minor.to_string(),
        }])
    );
    let text = run(dir, &["stats"]);
    assert!(
        text.contains(&format!("{} sealed", inventory.sealed)),
        "{text}"
    );
    let cost_line = format!(
        "{}: {} minor units (known purchases: {})",
        cost.currency, cost.total_minor, cost.known_purchases
    );
    assert!(text.lines().any(|line| line.trim() == cost_line), "{text}");
}
