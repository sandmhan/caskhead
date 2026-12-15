//! F09/F17 (#11/#17): read-only wishlist browsing through the actual binary.
use std::{fs, path::Path, process::Command};

use caskhead::{
    application::{
        BottleChange, ConversionTarget, ReleaseChange, add_wish, change_bottle, change_release,
        convert_wish, create_release,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleStatus, Price, ReleaseDetails, ReleaseId,
        WishId, WishPriority, WishTarget, WishlistDraft,
    },
    storage,
};
use serde_json::{Value, json};

const TARGET_MINOR: i64 = 719_382_564;
const TARGET_CURRENCY: &str = "EUR";
const WISH_DATE: &str = "2024-02-29";
const RARITY: &str = "synthetic-private-rarity";
const NOTES: &str = "synthetic-private-wish-notes";
const LINK: &str = "https://example.invalid/private-reference";
const DRAFT_NAME: &str = "Café First\nMoon\x1bNight Rye";
const SAVE_DATE: &str = "2025-03-01";
const CURRENT_NAME: &str = "Current\rCatalog Malt";
const RETIRED_NAME: &str = "Old Pot Still";
const SUPERSEDED_NAME: &str = "Prior Catalog Malt";
const PRIVATE_BRAND: &str = "Synthetic private brand";
const PRIVATE_RELEASE_NOTES: &str = "Synthetic private release notes";

const fn id(n: u8) -> [u8; 16] {
    (0x88a6f803_f80e_46b1_8b70_f45356a22100_u128 | n as u128).to_be_bytes()
}

fn uuid(n: u8) -> String {
    format!("88a6f803-f80e-46b1-8b70-f45356a221{n:02x}")
}

fn list(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .env_remove("CASKHEAD_DATA_DIR")
        .arg("--data-dir")
        .arg(dir)
        .args(["wishlist", "list"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
    assert!(output.stderr.is_empty(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn ids_in(page: &Value) -> Vec<&str> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["wish_id"].as_str().unwrap())
        .collect()
}

fn saved_wish(target: WishTarget, priority: WishPriority) -> WishlistDraft {
    WishlistDraft {
        target,
        priority,
        target_price: Some(Price {
            minor: TARGET_MINOR,
            currency: TARGET_CURRENCY.into(),
        }),
        date: Some(WISH_DATE.into()),
        rarity: Some(RARITY.into()),
        notes: Some(NOTES.into()),
        links: vec![LINK.into()],
    }
}

#[tokio::test]
async fn empty_wishlist_exits_successfully_in_both_formats() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let json: Value = serde_json::from_str(&list(dir.path(), &["--json"])).unwrap();
    assert_eq!(json, json!({"items": [], "next_before": null}));
    list(dir.path(), &[]);
    pool.close().await;
}

#[tokio::test]
async fn list_pages_by_save_time_then_descending_id_across_a_timestamp_tie() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    // Smaller IDs are newer. Eighteen older rows share the same timestamp,
    // including the first page's last row and the second page's first row.
    for n in [2, 4].into_iter().chain(6..=23) {
        let timestamp = if n < 6 {
            "2025-03-02 03:04:05"
        } else {
            "2025-03-01 03:04:05"
        };
        sqlx::query(
            "INSERT INTO wishlist (id, draft_name, priority, created_at, updated_at)
             VALUES (?, 'Paging fixture', 'normal', ?, ?)",
        )
        .bind(id(n))
        .bind(timestamp)
        .bind(timestamp)
        .execute(&pool)
        .await
        .unwrap();
    }
    let first: Value = serde_json::from_str(&list(dir.path(), &["--json"])).unwrap();
    let newest: Vec<_> = [4, 2]
        .into_iter()
        .chain((16..=23).rev())
        .map(uuid)
        .collect();
    let older: Vec<_> = (6..=15).rev().map(uuid).collect();
    assert_eq!(ids_in(&first), newest);
    let cursor = first["next_before"].as_str().unwrap();
    assert_eq!(Some(cursor), ids_in(&first).last().copied());

    // Require the cursor outside the item listing, but not any particular hint wording.
    let text = list(dir.path(), &[]);
    for wish_id in &newest {
        assert!(text.contains(wish_id), "missing {wish_id}: {text:?}");
    }
    for wish_id in &older {
        assert!(!text.contains(wish_id), "unexpected {wish_id}: {text:?}");
    }
    let text_cursor = text
        .matches(cursor)
        .nth(1)
        .expect("no continuation after the listed wish ID");
    let second: Value =
        serde_json::from_str(&list(dir.path(), &["--before", text_cursor, "--json"])).unwrap();
    assert_eq!(ids_in(&second), older);
    // Exactly ten items remain, with no lookahead or continuation.
    assert_eq!(second.get("next_before"), Some(&Value::Null));
    let text = list(dir.path(), &["--before", text_cursor]);
    for wish_id in &older {
        assert!(text.contains(wish_id), "missing {wish_id}: {text:?}");
    }
    for wish_id in &newest {
        assert!(!text.contains(wish_id), "unexpected {wish_id}: {text:?}");
    }
    let end: Value =
        serde_json::from_str(&list(dir.path(), &["--before", &uuid(6), "--json"])).unwrap();
    assert_eq!(end, json!({"items": [], "next_before": null}));
    pool.close().await;
}

#[tokio::test]
async fn list_projects_current_names_retirement_and_conversion_without_private_details() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let active = ReleaseId(id(0xa1));
    let retired = ReleaseId(id(0xa2));
    let draft_release = ReleaseId(id(0xa3));
    let bottle_id = BottleId(id(0xb1));
    let draft_wish = WishId(id(0xc3));
    let old_details = ReleaseDetails {
        name: SUPERSEDED_NAME.into(),
        brand: Some(PRIVATE_BRAND.into()),
        notes: Some(PRIVATE_RELEASE_NOTES.into()),
        ..Default::default()
    };
    let active_release = create_release(&pool, active, &old_details).await.unwrap();
    let retired_release = create_release(
        &pool,
        retired,
        &ReleaseDetails {
            name: RETIRED_NAME.into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    for (wish, target, priority) in [
        (
            WishId(id(0xc1)),
            WishTarget::Release(active),
            WishPriority::Low,
        ),
        (
            WishId(id(0xc2)),
            WishTarget::Release(retired),
            WishPriority::Normal,
        ),
        (
            draft_wish,
            WishTarget::DraftName(DRAFT_NAME.into()),
            WishPriority::High,
        ),
    ] {
        add_wish(&pool, wish, saved_wish(target, priority))
            .await
            .unwrap();
    }
    let renamed = ReleaseDetails {
        name: CURRENT_NAME.into(),
        ..old_details
    };
    change_release(
        &pool,
        active,
        active_release.revision,
        ReleaseChange::Edit(&renamed),
    )
    .await
    .unwrap();
    change_release(
        &pool,
        retired,
        retired_release.revision,
        ReleaseChange::Archive,
    )
    .await
    .unwrap();
    let bottle = convert_wish(
        &pool,
        draft_wish,
        ConversionTarget::New {
            release_id: draft_release,
        },
        bottle_id,
        BottleContents::new(700, 700, BottleStatus::Sealed).unwrap(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    change_bottle(&pool, bottle_id, bottle.revision, BottleChange::Archive)
        .await
        .unwrap();

    // Fix the time independently of the application clock so the ID tie-break is deterministic.
    sqlx::query("UPDATE wishlist SET created_at = ?, updated_at = ?")
        .bind(format!("{SAVE_DATE} 03:04:05"))
        .bind(format!("{SAVE_DATE} 03:04:05"))
        .execute(&pool)
        .await
        .unwrap();

    // Keep committed changes in WAL while the CLI reads in another process.
    let db = dir.path().join("caskhead.sqlite3");
    let wal = dir.path().join("caskhead.sqlite3-wal");
    let db_before = fs::read(&db).unwrap();
    let wal_before = fs::read(&wal).unwrap();
    let output = list(dir.path(), &["--json"]);
    let page: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(
        page,
        json!({
            "items": [
                {"wish_id": uuid(0xc3), "name": DRAFT_NAME, "priority": "high", "release_id": null, "release_archived": null, "converted": true},
                {"wish_id": uuid(0xc2), "name": RETIRED_NAME, "priority": "normal", "release_id": uuid(0xa2), "release_archived": true, "converted": false},
                {"wish_id": uuid(0xc1), "name": CURRENT_NAME, "priority": "low", "release_id": uuid(0xa1), "release_archived": false, "converted": false}
            ],
            "next_before": null
        })
    );

    let text = list(dir.path(), &[]);
    assert!(
        serde_json::from_str::<Value>(&text).is_err(),
        "expected human-readable text: {text:?}"
    );
    for n in [0xc1, 0xc2, 0xc3] {
        assert!(text.contains(&uuid(n)), "missing wish ID: {text:?}");
    }
    assert!(
        text.contains(RETIRED_NAME),
        "missing retired name: {text:?}"
    );
    for (left, right) in [
        ("First", "Moon"),
        ("Moon", "Night Rye"),
        ("Current", "Catalog Malt"),
    ] {
        let between = text
            .split_once(left)
            .unwrap()
            .1
            .split_once(right)
            .unwrap()
            .0;
        assert!(
            !between.trim().is_empty() && !between.contains(char::is_control),
            "expected a visible, escaped control between {left} and {right}: {text:?}"
        );
    }
    let lowercase = text.to_lowercase();
    for priority in ["low", "normal", "high"] {
        assert!(lowercase.contains(priority), "missing priority: {text:?}");
    }
    assert!(
        lowercase.contains("retired") || lowercase.contains("archived"),
        "missing retirement state: {text:?}"
    );
    assert!(
        lowercase.contains("converted"),
        "missing conversion state: {text:?}"
    );
    for private in [
        TARGET_CURRENCY,
        &TARGET_MINOR.to_string(),
        WISH_DATE,
        SAVE_DATE,
        RARITY,
        NOTES,
        LINK,
        SUPERSEDED_NAME,
        PRIVATE_BRAND,
        PRIVATE_RELEASE_NOTES,
        &uuid(0xa3),
        &uuid(0xb1),
        &uuid(0xb1).replace('-', ""),
    ] {
        assert!(!text.contains(private), "leaked {private:?}: {text:?}");
    }
    assert_eq!(fs::read(db).unwrap(), db_before);
    assert_eq!(fs::read(wal).unwrap(), wal_before);
    pool.close().await;
}
