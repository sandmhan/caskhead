//! F15: invalid private logical imports must not disclose input or change the destination.

use caskhead::{
    application::{
        BottleChange, JsonImportError, change_bottle, create_bottle, create_release, export_json,
        import_json,
    },
    domain::{Acquisition, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId},
    storage,
};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::path::Path;

const SECRET: &str = "synthetic-private-import-sentinel";
const OTHER_ID: &str = "bcdef012-3456-4abc-8def-012345678902";
const MISSING_ID: &str = "abcdef01-2345-4abc-8def-012345678999";

async fn seed(pool: &SqlitePool, suffix: u8) -> BottleId {
    let release =
        ReleaseId((0xabcdef01_2345_4abc_8def_012345678900_u128 | suffix as u128).to_be_bytes());
    let bottle =
        BottleId((0xbcdef012_3456_4abc_8def_012345678900_u128 | suffix as u128).to_be_bytes());
    create_release(
        pool,
        release,
        &ReleaseDetails {
            name: SECRET.into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    create_bottle(
        pool,
        bottle,
        release,
        BottleContents::new(700, 700, BottleStatus::Sealed).unwrap(),
        Acquisition::default(),
    )
    .await
    .unwrap();
    bottle
}

async fn document(pool: &SqlitePool) -> Value {
    let mut bytes = Vec::new();
    export_json(pool, &mut bytes).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn fixture() -> Value {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    seed(&pool, 1).await;
    let value = document(&pool).await;
    pool.close().await;
    value
}

fn assert_redacted(error: &JsonImportError) {
    assert!(
        !format!("{error}").contains(SECRET),
        "Display leaked private input"
    );
    assert!(
        !format!("{error:?}").contains(SECRET),
        "Debug leaked private input"
    );
}

async fn reopen_entities(path: &Path) -> Value {
    // Verify the existing destination without recreating or migrating it.
    let pool = storage::open_current_read_only(path).await.unwrap();
    let value = document(&pool).await;
    pool.close().await;
    value["entities"].clone()
}

async fn reject_unchanged(bytes: &[u8], nonempty: bool, case: &str) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    if nonempty {
        seed(&pool, 3).await;
    }
    let before = document(&pool).await["entities"].clone();
    let error = import_json(&pool, bytes).await.expect_err(case);
    assert_redacted(&error);
    assert!(
        matches!(
            (nonempty, &error),
            (true, JsonImportError::NotEmpty) | (false, JsonImportError::Invalid)
        ),
        "unexpected error after {case}: {error:?}"
    );
    pool.close().await;
    assert_eq!(
        reopen_entities(dir.path()).await,
        before,
        "destination changed after {case}"
    );
}

#[tokio::test]
async fn rejects_invalid_envelope_fields_and_types_without_writes() {
    let original = fixture().await;
    let mut cases = Vec::new();
    let mut v = original.clone();
    v["schema_version"] = json!(2);
    cases.push(("unsupported version", v));
    let mut v = original.clone();
    // An error that echoes an unknown key could disclose private input too.
    v[SECRET] = json!(true);
    cases.push(("unknown envelope field", v));
    let mut v = original.clone();
    v.as_object_mut().unwrap().remove("exported_at");
    cases.push(("missing envelope field", v));
    let mut v = original.clone();
    v["entities"]["unexpected"] = json!([]);
    cases.push(("unknown entity", v));
    let mut v = original.clone();
    v["entities"].as_object_mut().unwrap().remove("release");
    cases.push(("missing entity", v));
    let mut v = original.clone();
    v["schema_version"] = json!("1");
    cases.push(("wrong version type", v));
    let mut v = original.clone();
    v["entities"]["release"] = json!({});
    cases.push(("wrong entity type", v));
    let mut v = original.clone();
    v["entities"]["release"][0]["unexpected"] = json!(SECRET);
    cases.push(("unknown row field", v));
    let mut v = original.clone();
    v["entities"]["release"][0]
        .as_object_mut()
        .unwrap()
        .remove("name");
    cases.push(("missing row field", v));
    let mut v = original.clone();
    v["entities"]["release"][0]
        .as_object_mut()
        .unwrap()
        .remove("brand");
    cases.push(("missing nullable field", v));
    let mut v = original.clone();
    v["entities"]["release"][0]["name"] = json!(42);
    cases.push(("wrong row field type", v));
    let mut v = original;
    v["entities"]["bottle"][0]["capacity_ml"] = json!(SECRET);
    cases.push(("private text in an integer field", v));
    for (case, value) in cases {
        reject_unchanged(&serde_json::to_vec(&value).unwrap(), false, case).await;
    }
}

#[tokio::test]
async fn rejects_noncanonical_keys_numbers_and_timestamps() {
    let original = fixture().await;
    for (field, value) in [
        ("revision", json!(1)),
        ("revision", json!("01")),
        ("revision", json!("9223372036854775808")),
        ("id", json!(OTHER_ID.to_ascii_uppercase())),
        ("created_at", json!("2023-02-29 01:02:03")),
        ("updated_at", json!("2024-02-29 24:00:00")),
    ] {
        let mut bad = original.clone();
        bad["entities"]["bottle"][0][field] = value;
        reject_unchanged(&serde_json::to_vec(&bad).unwrap(), false, field).await;
    }
    let mut bad = original;
    let mut later = bad["entities"]["bottle"][0].clone();
    later["id"] = json!(OTHER_ID);
    bad["entities"]["bottle"]
        .as_array_mut()
        .unwrap()
        .insert(0, later);
    reject_unchanged(&serde_json::to_vec(&bad).unwrap(), false, "descending IDs").await;
}

#[tokio::test]
async fn rejects_duplicate_object_keys_at_envelope_and_row_levels() {
    let original = serde_json::to_string(&fixture().await).unwrap();
    let envelope = original.replacen('{', "{\"schema_version\":1,", 1);
    reject_unchanged(envelope.as_bytes(), false, "duplicate envelope key").await;
    let field = format!("\"name\":\"{SECRET}\"");
    assert_eq!(original.matches(&field).count(), 1);
    let duplicate = original.replacen(&field, &format!("{field},{field}"), 1);
    reject_unchanged(duplicate.as_bytes(), false, "duplicate row key").await;
}

#[tokio::test]
async fn rejects_dangling_references_and_duplicate_ids() {
    let original = fixture().await;
    let mut dangling = original.clone();
    dangling["entities"]["bottle"][0]["release_id"] = json!(MISSING_ID);
    reject_unchanged(
        &serde_json::to_vec(&dangling).unwrap(),
        false,
        "dangling reference",
    )
    .await;
    let mut duplicate = original;
    let release = duplicate["entities"]["release"][0].clone();
    duplicate["entities"]["release"]
        .as_array_mut()
        .unwrap()
        .push(release);
    reject_unchanged(
        &serde_json::to_vec(&duplicate).unwrap(),
        false,
        "duplicate id",
    )
    .await;
}

#[tokio::test]
async fn invalid_later_bottle_leaves_destination_empty() {
    let mut value = fixture().await;
    // The valid release and first bottle precede this distinct, invalid bottle. Whether
    // rejected during validation or insertion, none of them may survive a reopen.
    let mut bad = value["entities"]["bottle"][0].clone();
    bad["id"] = json!(OTHER_ID);
    bad["capacity_ml"] = json!(0);
    value["entities"]["bottle"]
        .as_array_mut()
        .unwrap()
        .push(bad);
    reject_unchanged(
        &serde_json::to_vec(&value).unwrap(),
        false,
        "late invalid bottle",
    )
    .await;
}

#[tokio::test]
async fn history_cannot_change_a_bottles_release() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let bottle = seed(&pool, 1).await;
    seed(&pool, 2).await;
    change_bottle(&pool, bottle, 1, BottleChange::Archive)
        .await
        .unwrap();
    let mut value = document(&pool).await;
    pool.close().await;

    // Change only the historical reference. Both releases exist, so foreign
    // keys alone cannot reject this transfer between catalog products.
    value["entities"]["bottle_history"][0]["release_id"] =
        value["entities"]["release"][1]["id"].clone();
    reject_unchanged(
        &serde_json::to_vec(&value).unwrap(),
        false,
        "history changes release identity",
    )
    .await;
}

#[tokio::test]
async fn domain_failures_after_insertion_roll_back_every_table() {
    let original = fixture().await;
    let mut bad = original.clone();
    bad["entities"]["bottle"][0]["currency"] = json!("ZZZ");
    bad["entities"]["bottle"][0]["cost_minor"] = json!("10");
    reject_unchanged(
        &serde_json::to_vec(&bad).unwrap(),
        false,
        "unknown currency",
    )
    .await;

    let mut bad = original.clone();
    bad["entities"]["flight"] = json!([{
        "id":OTHER_ID, "slot_count":2, "revealed":0, "revision":"1",
        "created_at":"2024-02-29 12:34:56"
    }]);
    reject_unchanged(
        &serde_json::to_vec(&bad).unwrap(),
        false,
        "missing flight slots",
    )
    .await;

    let mut bad = original;
    bad["entities"]["wishlist"] = json!([{
        "id":OTHER_ID, "release_id":null, "draft_name":"Sample", "priority":"normal",
        "target_minor":null, "currency":null, "rarity":null, "date":null, "notes":null,
        "created_at":"2024-02-29 12:34:56", "updated_at":"2024-02-29 12:34:56", "revision":"1"
    }]);
    bad["entities"]["wishlist_link"] =
        json!([{"wish_id":OTHER_ID,"position":1,"link":"https://example.test/reference"}]);
    reject_unchanged(&serde_json::to_vec(&bad).unwrap(), false, "wish link gap").await;
}

#[tokio::test]
async fn invalid_null_and_archived_marker_are_document_errors_not_storage_failures() {
    let mut value = fixture().await;
    let mut missing = value.clone();
    missing["entities"]["release"][0]["name"] = Value::Null;
    reject_unchanged(&serde_json::to_vec(&missing).unwrap(), false, "null name").await;

    let bottle = &mut value["entities"]["bottle"][0];
    bottle["archive_at"] = json!("2024-02-29 12:34:56");
    let marker = json!({"bottle_id":bottle["id"], "revision":"1"});
    value["entities"]["bottle_metadata"] = json!([marker]);
    reject_unchanged(
        &serde_json::to_vec(&value).unwrap(),
        false,
        "archived metadata",
    )
    .await;
}

#[tokio::test]
async fn missing_history_trigger_refuses_even_a_first_revision() {
    let bytes = serde_json::to_vec(&fixture().await).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    sqlx::query("DROP TRIGGER remember_bottle")
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        import_json(&pool, &bytes).await,
        Err(JsonImportError::Storage)
    ));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    pool.close().await;
}

#[tokio::test]
async fn competing_imports_cannot_both_observe_an_empty_destination() {
    let value = fixture().await;
    let bytes = serde_json::to_vec_pretty(&value).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let (first, second) = tokio::join!(import_json(&pool, &bytes), import_json(&pool, &bytes));
    assert!(matches!(
        (first, second),
        (Ok(()), Err(JsonImportError::NotEmpty)) | (Err(JsonImportError::NotEmpty), Ok(()))
    ));
    pool.close().await;
    assert_eq!(reopen_entities(dir.path()).await, value["entities"]);
}

#[tokio::test]
async fn valid_document_does_not_replace_a_nonempty_destination() {
    let value = fixture().await;
    reject_unchanged(
        &serde_json::to_vec(&value).unwrap(),
        true,
        "nonempty destination",
    )
    .await;
}
