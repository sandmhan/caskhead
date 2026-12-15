//! F15: private logical JSON round trips keep relationships written by the application.

use caskhead::{
    application::{
        BottleChange, ConversionTarget, ReleaseChange, add_tasting, add_wish, bottle,
        bottle_revision, change_bottle, change_release, convert_wish, converted_bottle,
        create_bottle, create_release, export_json,
        flights::{create_flight, load_flight, score_flight},
        import_json, infinity, release, sets, tasting, wish,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleStatus, CollectionQuery, FlightId, Price,
        Rating, ReleaseDetails, ReleaseId, TastingDraft, TastingId, WishId, WishPriority,
        WishTarget, WishlistDraft, collectible_set::SetId, infinity::InfinityId,
    },
    storage,
};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::path::Path;
use tempfile::tempdir;

const fn id(suffix: u8) -> [u8; 16] {
    (0xabcdef01_2345_4abc_8def_012345678900_u128 | suffix as u128).to_be_bytes()
}

fn uuid(suffix: u8) -> String {
    format!("abcdef01-2345-4abc-8def-0123456789{suffix:02x}")
}

const RELEASE: ReleaseId = ReleaseId(id(0xa0));
const FIRST: BottleId = BottleId(id(0xb0));
const SECOND: BottleId = BottleId(id(0xb1));
const RELEASE_NAME: &str = "  Sample cœur rye  ";

async fn seed_release(pool: &SqlitePool) {
    create_release(
        pool,
        RELEASE,
        &ReleaseDetails {
            name: RELEASE_NAME.into(),
            abv_bp: Some(4250),
            ..Default::default()
        },
    )
    .await
    .unwrap();
}

async fn open_bottle(pool: &SqlitePool, id: BottleId) {
    create_bottle(
        pool,
        id,
        RELEASE,
        BottleContents::new(700, 500, BottleStatus::Opened).unwrap(),
        Acquisition::default(),
    )
    .await
    .unwrap();
}

async fn export(pool: &SqlitePool) -> Vec<u8> {
    let mut bytes = Vec::new();
    export_json(pool, &mut bytes).await.unwrap();
    bytes
}

async fn import_and_reopen(dir: &Path, bytes: &[u8], entities: &Value) -> SqlitePool {
    let target = storage::open(dir).await.unwrap();
    import_json(&target, bytes).await.unwrap();
    target.close().await;

    let reopened = storage::open_current_read_only(dir).await.unwrap();
    let reexported: Value = serde_json::from_slice(&export(&reopened).await).unwrap();
    // The envelope has a fresh export timestamp; every entity array must match exactly.
    assert_eq!(&reexported["entities"], entities);
    reopened
}

fn assert_fields(row: &Value, expected: Value) {
    // Indexing a Value would treat an omitted field as null; get distinguishes them.
    for (column, value) in expected.as_object().unwrap() {
        assert_eq!(row.get(column), Some(value), "column {column} in {row}");
    }
}

#[tokio::test]
async fn json_keeps_linked_tastings_wish_conversion_and_ordered_references() {
    let dir = tempdir().unwrap();
    let pool = storage::open(&dir.path().join("source")).await.unwrap();
    seed_release(&pool).await;
    open_bottle(&pool, SECOND).await;

    // Insert the higher wish ID first to exercise the first part of the link key.
    let catalog_wish = WishId(id(0xc1));
    let first_ref = "https://Z.example.invalid/é?q=one%20two#detail";
    let second_ref = "http://a.example.invalid/item?batch=001";
    let wish_note = "=private note\nSecond line  ";
    add_wish(
        &pool,
        catalog_wish,
        WishlistDraft {
            target: WishTarget::Release(RELEASE),
            priority: WishPriority::High,
            target_price: Some(Price {
                minor: i64::MAX,
                currency: "EUR".into(),
            }),
            rarity: None,
            date: None,
            notes: Some(wish_note.into()),
            links: vec![first_ref.into(), second_ref.into(), first_ref.into()],
        },
    )
    .await
    .unwrap();
    let draft_name = "  Sample draft  ";
    let draft_ref = "https://draft.example.invalid/#label";
    add_wish(
        &pool,
        WishId(id(0xc0)),
        WishlistDraft {
            target: WishTarget::DraftName(draft_name.into()),
            priority: WishPriority::Low,
            target_price: None,
            rarity: None,
            date: None,
            notes: None,
            links: vec![draft_ref.into()],
        },
    )
    .await
    .unwrap();
    let purchase = convert_wish(
        &pool,
        catalog_wish,
        ConversionTarget::Existing {
            release_id: RELEASE,
            revision: 1,
        },
        FIRST,
        BottleContents::new(700, 700, BottleStatus::Sealed).unwrap(),
        Acquisition {
            cost: Some(Price {
                minor: 9_007_199_254_740_993,
                currency: "USD".into(),
            }),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    let unrated = TastingDraft {
        date: "2024-02-29".into(),
        ..Default::default()
    };
    let nose = "  Café & oak  ";
    for (suffix, bottle, draft) in [
        (0xd1, SECOND, unrated.clone()),
        (
            0xd0,
            FIRST,
            TastingDraft {
                nose: Some(nose.into()),
                rating: Some(Rating::from_tenths(0).unwrap()),
                tags: vec!["Vanilla".into(), "Oak".into()],
                ..unrated
            },
        ),
    ] {
        add_tasting(
            &pool,
            TastingId(id(suffix)),
            draft.for_bottle(bottle).unwrap(),
        )
        .await
        .unwrap();
    }
    change_bottle(&pool, FIRST, purchase.revision, BottleChange::Archive)
        .await
        .unwrap();

    let bytes = export(&pool).await;
    pool.close().await;
    let document: Value = serde_json::from_slice(&bytes).unwrap();
    let entities = &document["entities"];
    let bottles = entities["bottle"].as_array().unwrap();
    assert_eq!(bottles.len(), 2);
    assert_fields(
        &bottles[0],
        json!({
            "id":uuid(0xb0), "release_id":uuid(0xa0), "revision":"2",
            "cost_minor":"9007199254740993", "currency":"USD"
        }),
    );
    assert!(bottles[0]["archive_at"].is_string());
    assert_fields(
        &bottles[1],
        json!({
            "id":uuid(0xb1), "release_id":uuid(0xa0), "revision":"1",
            "cost_minor":null, "currency":null, "archive_at":null
        }),
    );

    let tastings = entities["tasting"].as_array().unwrap();
    assert_eq!(tastings.len(), 2);
    assert_fields(
        &tastings[0],
        json!({
            "id":uuid(0xd0), "bottle_id":uuid(0xb0), "date":"2024-02-29", "revision":"1",
            "rating":0, "nose":nose, "palate":null, "finish":null, "notes":null
        }),
    );
    assert_fields(
        &tastings[1],
        json!({
            "id":uuid(0xd1), "bottle_id":uuid(0xb1), "date":"2024-02-29", "revision":"1",
            "rating":null, "nose":null, "palate":null, "finish":null, "notes":null
        }),
    );
    assert_eq!(
        entities["tasting_tag"],
        json!([
            {"tasting_id":uuid(0xd0), "tag":"oak"}, {"tasting_id":uuid(0xd0), "tag":"vanilla"}
        ])
    );

    let wishes = entities["wishlist"].as_array().unwrap();
    assert_eq!(wishes.len(), 2);
    assert_fields(
        &wishes[0],
        json!({
            "id":uuid(0xc0), "release_id":null, "draft_name":draft_name,
            "target_minor":null, "currency":null, "notes":null
        }),
    );
    assert_fields(
        &wishes[1],
        json!({
            "id":uuid(0xc1), "release_id":uuid(0xa0), "draft_name":null,
            "target_minor":"9223372036854775807", "currency":"EUR", "notes":wish_note
        }),
    );
    assert_eq!(
        entities["wishlist_link"],
        json!([
            {"wish_id":uuid(0xc0), "position":0, "link":draft_ref},
            {"wish_id":uuid(0xc1), "position":0, "link":first_ref},
            {"wish_id":uuid(0xc1), "position":1, "link":second_ref},
            {"wish_id":uuid(0xc1), "position":2, "link":first_ref}
        ])
    );
    assert_eq!(
        entities["wishlist_conversion"],
        json!([
            {"wish_id":uuid(0xc1), "bottle_id":uuid(0xb0)}
        ])
    );

    let restored = import_and_reopen(&dir.path().join("restored"), &bytes, entities).await;
    let rated = tasting(&restored, TastingId(id(0xd0))).await.unwrap();
    assert_eq!(rated.bottle_id(), FIRST);
    assert_eq!(
        rated.details().rating,
        Some(Rating::from_tenths(0).unwrap())
    );
    assert_eq!(rated.details().tags, ["oak", "vanilla"]);
    let unrated = tasting(&restored, TastingId(id(0xd1))).await.unwrap();
    assert_eq!(unrated.bottle_id(), SECOND);
    assert_eq!(unrated.details().rating, None);

    let catalog = wish(&restored, catalog_wish).await.unwrap();
    assert_eq!(catalog.target, WishTarget::Release(RELEASE));
    assert_eq!(catalog.links, [first_ref, second_ref, first_ref]);
    assert_eq!(
        converted_bottle(&restored, catalog_wish).await.unwrap(),
        Some(FIRST)
    );
    let converted = bottle(&restored, FIRST).await.unwrap();
    assert_eq!(converted.release_id, RELEASE);
    assert!(converted.archived);
    let draft_id = WishId(id(0xc0));
    let draft = wish(&restored, draft_id).await.unwrap();
    assert_eq!(draft.target, WishTarget::DraftName(draft_name.into()));
    assert_eq!(draft.links, [draft_ref]);
    assert_eq!(converted_bottle(&restored, draft_id).await.unwrap(), None);
    restored.close().await;
}

#[tokio::test]
async fn each_infinity_addition_requires_a_distinct_debit_from_the_linked_bottle() {
    check_distinct_debits([0xe1, 0xe1]).await;
}

#[tokio::test]
async fn two_blends_cannot_share_one_source_debit() {
    check_distinct_debits([0xe1, 0xe2]).await;
}

async fn check_distinct_debits(blends: [u8; 2]) {
    let dir = tempdir().unwrap();
    let pool = storage::open(&dir.path().join("source")).await.unwrap();
    seed_release(&pool).await;
    open_bottle(&pool, FIRST).await;
    open_bottle(&pool, SECOND).await;
    for (index, key) in blends.into_iter().enumerate() {
        let blend = InfinityId(id(key));
        let revision = index as i64 + 1;
        let new_blend = index == 0 || key != blends[0];
        if new_blend {
            infinity::create(&pool, blend, "Sample", 200).await.unwrap();
        }
        infinity::change(
            &pool,
            blend,
            if new_blend { 1 } else { revision },
            infinity::Change::Add {
                source: FIRST,
                bottle_revision: revision,
                release_revision: 1,
                volume_ml: 20,
            },
        )
        .await
        .unwrap();
    }
    let bytes = export(&pool).await;
    pool.close().await;
    let original: Value = serde_json::from_slice(&bytes).unwrap();
    let mut unrelated = original.clone();
    unrelated["entities"]["infinity_entry"][0]["bottle_id"] = json!(uuid(0xb1));
    let mut reused = original.clone();
    // Two identical additions but only the first transition still debits 20 mL.
    reused["entities"]["bottle"][0]["remaining_ml"] = json!(480);
    let mut wrong_amount = original.clone();
    wrong_amount["entities"]["infinity_entry"][1]["volume_ml"] = json!(10);
    let path = dir.path().join("destination");
    for bad in [unrelated, reused, wrong_amount] {
        let pool = storage::open(&path).await.unwrap();
        let before: Value = serde_json::from_slice(&export(&pool).await).unwrap();
        assert!(matches!(
            import_json(&pool, &serde_json::to_vec(&bad).unwrap()).await,
            Err(caskhead::application::JsonImportError::Invalid)
        ));
        pool.close().await;
        let check = storage::open_current_read_only(&path).await.unwrap();
        let after: Value = serde_json::from_slice(&export(&check).await).unwrap();
        assert_eq!(after["entities"], before["entities"]);
        check.close().await;
    }
    import_and_reopen(&path, &bytes, &original["entities"])
        .await
        .close()
        .await;
}

#[tokio::test]
async fn json_keeps_unrevealed_flight_order_ledger_history_and_set_slots() {
    let dir = tempdir().unwrap();
    let pool = storage::open(&dir.path().join("source")).await.unwrap();
    seed_release(&pool).await;
    open_bottle(&pool, SECOND).await;
    open_bottle(&pool, FIRST).await;

    let flight_id = FlightId(id(0xe0));
    let flight = create_flight(&pool, flight_id, &CollectionQuery::default(), 2)
        .await
        .unwrap();
    score_flight(
        &pool,
        flight_id,
        1,
        1,
        Some(Rating::from_tenths(0).unwrap()),
    )
    .await
    .unwrap();
    let expected_items: Vec<_> = flight
        .assignments()
        .iter()
        .enumerate()
        .map(|(index, &bottle)| {
            let bottle_id = match bottle {
                FIRST => uuid(0xb0),
                SECOND => uuid(0xb1),
                _ => panic!("draw assigned an unexpected bottle"),
            };
            json!({"flight_id":uuid(0xe0), "slot":index + 1, "bottle_id":bottle_id,
                   "rating":if index == 0 { Some(0) } else { None }})
        })
        .collect();

    let blend_id = InfinityId(id(0xe1));
    let blend_name = "  Sample blend  ";
    infinity::create(&pool, blend_id, blend_name, 200)
        .await
        .unwrap();
    infinity::change(
        &pool,
        blend_id,
        1,
        infinity::Change::Add {
            source: FIRST,
            bottle_revision: 1,
            release_revision: 1,
            volume_ml: 20,
        },
    )
    .await
    .unwrap();
    // Crossing 9 catches sorting by the exported string instead of the integer key.
    for revision in 2..=11 {
        infinity::change(
            &pool,
            blend_id,
            revision,
            infinity::Change::Withdraw { volume_ml: 1 },
        )
        .await
        .unwrap();
    }
    change_release(
        &pool,
        RELEASE,
        1,
        ReleaseChange::Edit(&ReleaseDetails {
            name: "Renamed sample".into(),
            abv_bp: Some(5000),
            ..Default::default()
        }),
    )
    .await
    .unwrap();

    let set_id = SetId(id(0xe2));
    let first_label = "  Z — first edition  ";
    let second_label = "A — second edition";
    sets::create(&pool, set_id, "Sample series", &[first_label, second_label])
        .await
        .unwrap();
    sets::change_link(&pool, set_id, 1, 2, Some((SECOND, 1)))
        .await
        .unwrap();
    change_bottle(&pool, SECOND, 1, BottleChange::Archive)
        .await
        .unwrap();

    let bytes = export(&pool).await;
    pool.close().await;
    let document: Value = serde_json::from_slice(&bytes).unwrap();
    let entities = &document["entities"];
    assert_fields(
        &entities["flight"][0],
        json!({
            "id":uuid(0xe0), "slot_count":2, "revision":"2", "revealed":0
        }),
    );
    assert_eq!(entities["flight_item"], Value::Array(expected_items));

    assert_fields(
        &entities["infinity"][0],
        json!({
            "id":uuid(0xe1), "name":blend_name, "capacity_ml":200, "revision":"12"
        }),
    );
    let ledger = entities["infinity_entry"].as_array().unwrap();
    assert_eq!(ledger.len(), 11);
    assert_fields(
        &ledger[0],
        json!({
            "infinity_id":uuid(0xe1), "position":"1", "bottle_id":uuid(0xb0),
            "source_name":RELEASE_NAME, "volume_ml":20, "abv_bp":4250
        }),
    );
    for (position, row) in (2..=11).zip(&ledger[1..]) {
        assert_fields(
            row,
            json!({
                "infinity_id":uuid(0xe1), "position":position.to_string(), "bottle_id":null,
                "source_name":null, "volume_ml":1, "abv_bp":null
            }),
        );
    }
    assert_fields(
        &entities["bottle_history"][0],
        json!({
            "bottle_id":uuid(0xb0), "release_id":uuid(0xa0), "revision":"1", "remaining_ml":500
        }),
    );
    assert_fields(
        &entities["bottle"][0],
        json!({
            "id":uuid(0xb0), "release_id":uuid(0xa0), "revision":"2", "remaining_ml":480
        }),
    );

    assert_fields(
        &entities["collectible_set"][0],
        json!({
            "id":uuid(0xe2), "name":"Sample series", "slot_count":2, "revision":"2"
        }),
    );
    assert_eq!(
        entities["slot"],
        json!([
            {"set_id":uuid(0xe2), "position":1, "label":first_label, "bottle_id":null},
            {"set_id":uuid(0xe2), "position":2, "label":second_label, "bottle_id":uuid(0xb1)}
        ])
    );

    let restored = import_and_reopen(&dir.path().join("restored"), &bytes, entities).await;
    let saved_flight = load_flight(&restored, flight_id).await.unwrap();
    assert_eq!(saved_flight.assignments(), flight.assignments());
    assert_eq!(saved_flight.revision(), 2);
    assert!(!saved_flight.revealed());
    assert_eq!(
        serde_json::to_value(saved_flight.blind_sheet()).unwrap(),
        json!([{ "slot": 1, "rating_tenths": 0 }, { "slot": 2, "rating_tenths": null }])
    );

    let live_release = release(&restored, RELEASE).await.unwrap();
    assert_eq!(live_release.details.name, "Renamed sample");
    assert_eq!(live_release.details.abv_bp, Some(5000));
    let saved_blend = infinity::load(&restored, blend_id).await.unwrap();
    assert_eq!(saved_blend.name, blend_name);
    assert_eq!(saved_blend.revision, 12);
    assert_eq!(saved_blend.blend.remaining_ml(), 10);
    let strength = saved_blend.blend.abv_bp().unwrap();
    assert_eq!(strength.numerator_decimal(), "4250");
    assert_eq!(strength.denominator_decimal(), "1");
    let mut parts = saved_blend.blend.composition();
    assert_eq!(parts.len(), 1);
    let part = parts.next().unwrap();
    assert_eq!(part.source().bottle, FIRST);
    assert_eq!(part.source().name, RELEASE_NAME);
    assert_eq!(part.abv_bp(), 4250);
    assert_eq!(part.remaining_ml().numerator_decimal(), "10");
    assert_eq!(part.remaining_ml().denominator_decimal(), "1");
    let source = bottle(&restored, part.source().bottle).await.unwrap();
    let prior = bottle_revision(&restored, source.id, 1).await.unwrap();
    assert_eq!(source.contents.remaining_ml(), 480);
    assert_eq!(prior.contents.remaining_ml(), 500);

    let saved_set = sets::load(&restored, set_id).await.unwrap();
    assert_eq!(saved_set.active_count, 0);
    assert_eq!(saved_set.slots.len(), 2);
    assert_eq!(saved_set.slots[0].bottle_id, None);
    assert_eq!(saved_set.slots[1].bottle_id, Some(SECOND));
    assert!(saved_set.slots[1].archived);
    restored.close().await;
}
