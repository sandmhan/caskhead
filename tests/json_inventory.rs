//! F15 inventory JSON round trip between migrated, synthetic SQLite collections.

use std::num::NonZeroU32;

use caskhead::{
    application::{
        BottleChange, JsonExportError, JsonImportError, ReleaseChange, bottle_metadata,
        bottle_photo, bottle_revision, change_bottle, change_release, create_bottle,
        create_release, export_json, import_json, set_bottle_photo,
    },
    domain::{
        Acquisition, Barcode, BottleContents, BottleId, BottleMetadata, BottleStatus, FieldValue,
        Price, ReleaseDetails, ReleaseId, Symbology,
        catalog_matches::{CatalogChoice, CatalogMapping},
    },
    media::PhotoProcessor,
    storage::{self, barcodes::save_mapping},
};
use serde_json::{Value, json};

const DISTILLERY: [u8; 16] = 0xabcdef00_7821_4fed_a012_3456789abcde_u128.to_be_bytes();
const PRODUCT: ReleaseId = ReleaseId(0xa1b2c3d4_e5f6_4789_abcd_ef0123456789_u128.to_be_bytes());
const FIRST: BottleId = BottleId(0x1abcdef0_1234_4567_89ab_cdef01234567_u128.to_be_bytes());
const SECOND: BottleId = BottleId(0x2abcdef0_1234_4567_89ab_cdef01234567_u128.to_be_bytes());
const DISTILLERY_UUID: &str = "abcdef00-7821-4fed-a012-3456789abcde";
const RELEASE_UUID: &str = "a1b2c3d4-e5f6-4789-abcd-ef0123456789";
const FIRST_UUID: &str = "1abcdef0-1234-4567-89ab-cdef01234567";
const SECOND_UUID: &str = "2abcdef0-1234-4567-89ab-cdef01234567";
const PRIVATE_NOTES: &str = "=\"Étiquette\"\r\nkeep the spacing\t ";
const FIELD_TEXT: &str = " 001\n終 ";
const SESSION_SENTINEL: &str = "synth-session-secret-not-for-export";

#[tokio::test]
async fn round_trips_inventory_history_and_metadata_without_photos_or_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    sqlx::query(
        "INSERT INTO distillery (id, name, country, created_at, updated_at, revision)
         VALUES (?, 'Fixture distillery', 'GB', '2024-02-29 12:34:56', '2024-03-01 00:00:00', ?)",
    )
    .bind(DISTILLERY)
    .bind(i64::MAX)
    .execute(&pool)
    .await
    .unwrap();
    create_release(
        &pool,
        PRODUCT,
        &ReleaseDetails {
            name: "Sample rye".into(),
            kind: Some("Rye".into()),
            abv_bp: Some(4250),
            notes: Some(PRIVATE_NOTES.into()),
            distillery_id: Some(DISTILLERY),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    for package_ml in [u32::MAX, 700] {
        save_mapping(
            &pool,
            &CatalogMapping {
                barcode: Barcode::new(Symbology::UpcA, "012000003455").unwrap(),
                choice: CatalogChoice {
                    release_id: PRODUCT,
                    package_ml: NonZeroU32::new(package_ml).unwrap(),
                },
            },
        )
        .await
        .unwrap();
    }
    let original_purchase = Acquisition {
        purchase_date: Some("2024-02-29".into()),
        cost: Some(Price {
            minor: i64::MAX,
            currency: "USD".into(),
        }),
        location: Some("Shelf A".into()),
    };
    // Insert the larger primary key first to distinguish PK from insertion order.
    for (id, ml, acquisition) in [
        (
            SECOND,
            u32::MAX,
            Acquisition {
                cost: Some(Price {
                    minor: 0,
                    currency: "CAD".into(),
                }),
                ..Default::default()
            },
        ),
        (FIRST, 700, original_purchase.clone()),
    ] {
        create_bottle(
            &pool,
            id,
            PRODUCT,
            BottleContents::new(ml, ml, BottleStatus::Sealed).unwrap(),
            acquisition,
        )
        .await
        .unwrap();
    }
    let mut png = Vec::new();
    let mut image = png::Encoder::new(&mut png, 1, 1).write_header().unwrap();
    image.write_image_data(&[17]).unwrap();
    image.finish().unwrap();
    let photo = PhotoProcessor::default().prepare(png).await.unwrap();
    set_bottle_photo(&pool, SECOND, 1, photo).await.unwrap();
    let photo_path: String = sqlx::query_scalar("SELECT relative_path FROM photo")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(dir.path().join(&photo_path).is_file());
    // Session state is not an inventory table; unrelated files are not inputs.
    std::fs::write(dir.path().join("synthetic-session"), SESSION_SENTINEL).unwrap();

    let metadata = BottleMetadata::new(
        vec!["Gift".into(), " Batch ".into()],
        vec![
            ("Serial".into(), FieldValue::Integer(i64::MIN)),
            ("Label".into(), FieldValue::Text(FIELD_TEXT.into())),
            ("Opened by owner".into(), FieldValue::Flag(false)),
        ],
    )
    .unwrap();
    for (revision, change) in [
        (1, BottleChange::Metadata(metadata.clone())),
        (2, BottleChange::Acquisition(Acquisition::default())),
        (3, BottleChange::Metadata(BottleMetadata::default())),
        (4, BottleChange::Archive),
        (5, BottleChange::Restore),
        (6, BottleChange::Archive),
    ] {
        change_bottle(&pool, FIRST, revision, change).await.unwrap();
    }
    change_release(&pool, PRODUCT, 1, ReleaseChange::Archive)
        .await
        .unwrap();
    pool.close().await;

    let pool = storage::open_current_read_only(dir.path()).await.unwrap();
    let mut bytes = Vec::new();
    let result: Result<(), JsonExportError> = export_json(&pool, &mut bytes).await;
    result.unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    let document: Value = serde_json::from_str(text).unwrap();
    assert_eq!(document.as_object().unwrap().len(), 3);
    assert_eq!(document["schema_version"], json!(1));
    let time = document["exported_at"].as_str().unwrap();
    assert!(time.contains('T') && (time.ends_with('Z') || time.ends_with("+00:00")));
    let utc_seconds: Option<i64> = sqlx::query_scalar("SELECT unixepoch(?)")
        .bind(time)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(utc_seconds.is_some(), "invalid exported_at: {time}");

    let entities = document["entities"].as_object().unwrap();
    assert_eq!(entities.len(), 19);
    for table in [
        "collectible_set",
        "flight",
        "flight_item",
        "infinity",
        "infinity_entry",
        "slot",
        "tasting",
        "tasting_tag",
        "wishlist",
        "wishlist_conversion",
        "wishlist_link",
    ] {
        assert_eq!(entities.get(table), Some(&json!([])), "{table}");
    }
    for table in [
        "barcode",
        "bottle",
        "bottle_field",
        "bottle_history",
        "bottle_metadata",
        "bottle_tag",
        "distillery",
        "release",
    ] {
        let columns: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info(?) ORDER BY name")
                .bind(table)
                .fetch_all(&pool)
                .await
                .unwrap();
        let rows = entities[table].as_array().unwrap();
        assert!(!rows.is_empty(), "{table}");
        for row in rows {
            let mut keys: Vec<_> = row.as_object().unwrap().keys().cloned().collect();
            keys.sort_unstable();
            assert_eq!(keys, columns, "{table}");
        }
    }
    assert!(!entities.contains_key("photo"));
    assert!(!text.contains(&photo_path));
    assert!(!text.contains(SESSION_SENTINEL));

    assert_eq!(
        entities["distillery"],
        json!([{
            "id": DISTILLERY_UUID, "name": "Fixture distillery", "country": "GB", "region": null,
            "created_at": "2024-02-29 12:34:56", "updated_at": "2024-03-01 00:00:00",
            "revision": "9223372036854775807"
        }])
    );
    let releases = entities["release"].as_array().unwrap();
    assert_eq!(releases.len(), 1);
    let release = &releases[0];
    assert_eq!(release["id"], RELEASE_UUID);
    assert_eq!(release["distillery_id"], DISTILLERY_UUID);
    assert_eq!(release["type"], "Rye");
    assert_eq!(release["abv_bp"], json!(4250));
    assert_eq!(release["notes"], PRIVATE_NOTES);
    assert_eq!(release["brand"], Value::Null);
    assert_eq!(release["revision"], "2");
    assert!(release["archive_at"].is_string());
    assert_eq!(
        entities["barcode"],
        json!([
            {"gtin14": "00012000003455", "release_id": RELEASE_UUID, "package_ml": 700},
            {"gtin14": "00012000003455", "release_id": RELEASE_UUID, "package_ml": u32::MAX},
        ])
    );

    let bottles = entities["bottle"].as_array().unwrap();
    assert_eq!(bottles.len(), 2);
    let (cleared, active) = (&bottles[0], &bottles[1]);
    assert_eq!(cleared["id"], FIRST_UUID);
    assert_eq!(active["id"], SECOND_UUID);
    for row in bottles {
        assert_eq!(row["release_id"], RELEASE_UUID);
        assert_eq!(row["status"], "sealed");
    }
    assert_eq!(cleared["revision"], "7");
    assert!(cleared["archive_at"].is_string());
    for column in ["cost_minor", "currency", "purchase_date", "location"] {
        assert_eq!(cleared[column], Value::Null, "cleared {column}");
    }
    assert_eq!(active["cost_minor"], "0");
    assert_eq!(active["currency"], "CAD");
    assert_eq!(active["revision"], "2");
    assert_eq!(active["capacity_ml"], json!(u32::MAX));
    assert_eq!(active["remaining_ml"], json!(u32::MAX));
    assert_eq!(active["archive_at"], Value::Null);

    let history = entities["bottle_history"].as_array().unwrap();
    let history_keys: Vec<_> = history
        .iter()
        .map(|row| {
            (
                row["bottle_id"].as_str().unwrap(),
                row["revision"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        history_keys,
        [
            (FIRST_UUID, "1"),
            (FIRST_UUID, "2"),
            (FIRST_UUID, "3"),
            (FIRST_UUID, "4"),
            (FIRST_UUID, "5"),
            (FIRST_UUID, "6"),
            (SECOND_UUID, "1"),
        ]
    );
    assert_eq!(history[1]["release_id"], RELEASE_UUID);
    assert_eq!(history[1]["cost_minor"], "9223372036854775807");
    assert_eq!(history[1]["currency"], "USD");
    assert_eq!(history[1]["purchase_date"], "2024-02-29");
    assert_eq!(history[1]["location"], "Shelf A");
    assert_eq!(history[2]["cost_minor"], Value::Null);
    assert_eq!(history[3]["archive_at"], Value::Null);
    assert!(history[4]["archive_at"].is_string());
    assert_eq!(history[5]["archive_at"], Value::Null);
    assert_eq!(history[6]["cost_minor"], "0");

    assert_eq!(
        entities["bottle_metadata"],
        json!([
            {"bottle_id": FIRST_UUID, "revision": "2"},
            {"bottle_id": FIRST_UUID, "revision": "4"},
        ])
    );
    assert_eq!(
        entities["bottle_tag"],
        json!([
            {"bottle_id": FIRST_UUID, "revision": "2", "tag": "batch"},
            {"bottle_id": FIRST_UUID, "revision": "2", "tag": "gift"},
        ])
    );
    assert_eq!(
        entities["bottle_field"],
        json!([
            {"bottle_id": FIRST_UUID, "revision": "2", "name": "Label",
             "text_value": FIELD_TEXT, "integer_value": null, "flag_value": null},
            {"bottle_id": FIRST_UUID, "revision": "2", "name": "Opened by owner",
             "text_value": null, "integer_value": null, "flag_value": 0},
            {"bottle_id": FIRST_UUID, "revision": "2", "name": "Serial",
             "text_value": null, "integer_value": "-9223372036854775808", "flag_value": null},
        ])
    );
    pool.close().await;
    dir.close().unwrap();

    let restored_dir = tempfile::tempdir().unwrap();
    let pool = storage::open(restored_dir.path()).await.unwrap();
    let result: Result<(), JsonImportError> = import_json(&pool, &bytes).await;
    result.unwrap();
    pool.close().await;

    let pool = storage::open_current_read_only(restored_dir.path())
        .await
        .unwrap();
    let mut restored_bytes = Vec::new();
    export_json(&pool, &mut restored_bytes).await.unwrap();
    let restored: Value = serde_json::from_slice(&restored_bytes).unwrap();
    // The export time describes the snapshot, not the stored collection.
    assert_eq!(restored["entities"], document["entities"]);

    for revision in [2, 3] {
        assert_eq!(
            bottle_metadata(&pool, FIRST, revision).await.unwrap(),
            metadata,
            "revision {revision} must retain the last metadata replacement"
        );
    }
    for revision in [1, 4, 7] {
        assert_eq!(
            bottle_metadata(&pool, FIRST, revision).await.unwrap(),
            BottleMetadata::default(),
            "revision {revision} must have no tags or fields"
        );
    }
    for (revision, expected) in [
        (2, original_purchase),
        (3, Acquisition::default()),
        (7, Acquisition::default()),
    ] {
        assert_eq!(
            bottle_revision(&pool, FIRST, revision)
                .await
                .unwrap()
                .acquisition,
            expected,
            "acquisition at revision {revision}"
        );
    }

    // The photo edit still has revision 2 but restores neither a row nor a file.
    assert!(bottle_photo(&pool, SECOND, 2).await.unwrap().is_none());
    let photos: i64 = sqlx::query_scalar("SELECT count(*) FROM photo")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(photos, 0);
    let photo_dir = restored_dir.path().join("photos");
    assert!(!photo_dir.exists() || photo_dir.read_dir().unwrap().next().is_none());
    pool.close().await;
}
