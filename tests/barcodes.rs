//! Persisted barcode choices against the migrated SQLite schema.

use std::num::NonZeroU32;

use caskhead::{
    application::{ReleaseChange, bottle, change_release, create_bottle, create_release, release},
    domain::{
        Barcode, BottleContents, BottleId, BottleStatus, Release, ReleaseDetails, ReleaseId,
        Symbology,
        catalog_matches::{CatalogChoice, CatalogMapping, CatalogMatches},
    },
    storage::{
        self,
        barcodes::{
            EntryChoice, Error, entry_choices, lookup, save_mapping, save_mapping_at_revision,
        },
    },
};
use sqlx::SqlitePool;

const FIRST: ReleaseId = ReleaseId([1; 16]);
const SECOND: ReleaseId = ReleaseId([2; 16]);

fn scanned_upc() -> Barcode {
    Barcode::new(Symbology::UpcE, "01234505").unwrap()
}

fn choice(release_id: ReleaseId, package_ml: u32) -> CatalogChoice {
    CatalogChoice {
        release_id,
        package_ml: NonZeroU32::new(package_ml).unwrap(),
    }
}

fn entry_choice_keys(entries: &[EntryChoice]) -> Vec<CatalogChoice> {
    entries
        .iter()
        .map(|entry| CatalogChoice {
            release_id: entry.release_id,
            package_ml: entry.package_ml,
        })
        .collect()
}

fn mapping(barcode: &Barcode, choice: CatalogChoice) -> CatalogMapping {
    CatalogMapping {
        barcode: barcode.clone(),
        choice,
    }
}

async fn setup() -> (tempfile::TempDir, SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    (dir, pool)
}

async fn add_release(pool: &SqlitePool, id: ReleaseId) -> Release {
    create_release(
        pool,
        id,
        &ReleaseDetails {
            name: "Synthetic release".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn explicit_equivalent_mappings_persist_once_without_editing_inventory() {
    let (dir, pool) = setup().await;
    let product = add_release(&pool, FIRST).await;
    let purchase = create_bottle(
        &pool,
        BottleId([3; 16]),
        FIRST,
        BottleContents::new(700, 700, BottleStatus::Sealed).unwrap(),
        Default::default(),
    )
    .await
    .unwrap();
    let scanned = scanned_upc();
    let unknown = lookup(&pool, &scanned).await.unwrap();
    assert_eq!(unknown.matches, CatalogMatches::Unknown);
    assert_eq!(unknown.scanned, &scanned);
    assert!(entry_choices(&pool, &scanned).await.unwrap().is_empty());

    let selected = choice(FIRST, 750);
    let representations = [
        Barcode::new(Symbology::UpcA, "012000003455").unwrap(),
        Barcode::new(Symbology::Ean13, "0012000003455").unwrap(),
        scanned.clone(),
    ];
    for barcode in &representations {
        save_mapping(&pool, &mapping(barcode, selected))
            .await
            .unwrap();
    }
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    let result = lookup(&pool, &scanned).await.unwrap();
    assert_eq!(result.matches, CatalogMatches::Single(selected));
    assert_eq!(result.scanned, &scanned);
    let expected = [EntryChoice {
        release_id: FIRST,
        revision: product.revision,
        name: product.details.name.clone(),
        brand: None,
        package_ml: selected.package_ml,
    }];
    for barcode in &representations {
        assert_eq!(entry_choices(&pool, barcode).await.unwrap(), expected);
    }
    let keys: Vec<String> = sqlx::query_scalar("SELECT gtin14 FROM barcode")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(keys, [scanned.gtin14().to_owned()]);
    assert_eq!(release(&pool, FIRST).await.unwrap(), product);
    assert_eq!(bottle(&pool, purchase.id).await.unwrap(), purchase);
    pool.close().await;
}

#[tokio::test]
async fn a_confirmation_cannot_follow_a_release_across_retirement_and_restore() {
    let (_dir, pool) = setup().await;
    let shown = add_release(&pool, FIRST).await;
    let scanned = scanned_upc();
    let selected = mapping(&scanned, choice(FIRST, 750));
    let retired = change_release(&pool, FIRST, shown.revision, ReleaseChange::Archive)
        .await
        .unwrap();
    let current = change_release(&pool, FIRST, retired.revision, ReleaseChange::Restore)
        .await
        .unwrap();

    assert!(matches!(
        save_mapping_at_revision(&pool, &selected, shown.revision).await,
        Err(Error::ReleaseNotActive)
    ));
    assert_eq!(
        lookup(&pool, &scanned).await.unwrap().matches,
        CatalogMatches::Unknown
    );
    for _ in 0..2 {
        save_mapping_at_revision(&pool, &selected, current.revision)
            .await
            .unwrap();
    }
    assert!(matches!(
        save_mapping_at_revision(&pool, &selected, shown.revision).await,
        Err(Error::ReleaseNotActive)
    ));
    assert_eq!(
        lookup(&pool, &scanned).await.unwrap().matches,
        CatalogMatches::Single(selected.choice)
    );
    assert_eq!(release(&pool, FIRST).await.unwrap(), current);
    pool.close().await;
}

#[tokio::test]
async fn entry_choices_reflect_current_release_revision_and_label() {
    let (_dir, pool) = setup().await;
    let product = add_release(&pool, FIRST).await;
    let scanned = scanned_upc();
    let selected = choice(FIRST, 750);
    save_mapping(&pool, &mapping(&scanned, selected))
        .await
        .unwrap();
    assert_eq!(
        entry_choices(&pool, &scanned).await.unwrap()[0].revision,
        product.revision
    );

    let details = ReleaseDetails {
        name: "Synthetic rye".into(),
        brand: Some("Example".into()),
        notes: Some("Private release note".into()),
        ..Default::default()
    };
    let current = change_release(
        &pool,
        FIRST,
        product.revision,
        ReleaseChange::Edit(&details),
    )
    .await
    .unwrap();
    assert_ne!(current.revision, product.revision);
    assert_eq!(
        entry_choices(&pool, &scanned).await.unwrap(),
        [EntryChoice {
            release_id: FIRST,
            revision: current.revision,
            name: details.name,
            brand: details.brand,
            package_ml: selected.package_ml,
        }]
    );
    pool.close().await;
}

#[tokio::test]
async fn saved_mapping_survives_backup_and_scratch_restore() {
    let (_dir, pool) = setup().await;
    add_release(&pool, FIRST).await;
    let scanned = scanned_upc();
    let selected = choice(FIRST, 750);
    save_mapping(&pool, &mapping(&scanned, selected))
        .await
        .unwrap();

    let scratch = tempfile::tempdir().unwrap();
    let zip = scratch.path().join("collection.zip");
    storage::backup_zip(&pool, &zip).await.unwrap();
    pool.close().await;
    let restored = storage::restore_scratch(&zip, scratch.path())
        .await
        .unwrap();
    let copy = storage::open_current_read_only(restored.path())
        .await
        .unwrap();
    assert_eq!(
        lookup(&copy, &scanned).await.unwrap().matches,
        CatalogMatches::Single(selected)
    );
    copy.close().await;
}

#[tokio::test]
async fn schema_rejects_malformed_keys_invalid_volumes_and_missing_releases() {
    let (_dir, pool) = setup().await;
    add_release(&pool, FIRST).await;
    let scanned = scanned_upc();
    let insert = "INSERT INTO barcode (gtin14, release_id, package_ml) VALUES (?, ?, ?)";
    for (key, volume) in [
        ("0012000003455", 750_i64),
        ("0001200000345x", 750),
        ("00012000003455\0trailing", 750),
        (scanned.gtin14(), 0),
        (scanned.gtin14(), i64::from(u32::MAX) + 1),
    ] {
        let error = sqlx::query(insert)
            .bind(key)
            .bind(FIRST.0)
            .bind(volume)
            .execute(&pool)
            .await
            .unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().code().as_deref(),
            Some("275")
        );
    }
    let error = sqlx::query(insert)
        .bind(scanned.gtin14())
        .bind(SECOND.0)
        .bind(750_i64)
        .execute(&pool)
        .await
        .unwrap_err();
    assert!(
        error
            .as_database_error()
            .unwrap()
            .is_foreign_key_violation()
    );
    assert_eq!(
        lookup(&pool, &scanned).await.unwrap().matches,
        CatalogMatches::Unknown
    );
    pool.close().await;
}

#[tokio::test]
async fn distinct_releases_and_package_sizes_are_all_choices_in_domain_order() {
    let (_dir, pool) = setup().await;
    add_release(&pool, FIRST).await;
    add_release(&pool, SECOND).await;
    let scanned = scanned_upc();
    let expected = [
        choice(FIRST, 700),
        choice(FIRST, u32::MAX),
        choice(SECOND, 750),
    ];
    for choice in expected.into_iter().rev() {
        save_mapping(&pool, &mapping(&scanned, choice))
            .await
            .unwrap();
    }
    assert_eq!(
        lookup(&pool, &scanned).await.unwrap().matches,
        CatalogMatches::Ambiguous(expected.to_vec()),
    );
    assert_eq!(
        entry_choice_keys(&entry_choices(&pool, &scanned).await.unwrap()),
        expected
    );
    pool.close().await;
}

#[tokio::test]
async fn identical_digits_in_different_symbologies_keep_distinct_keys() {
    let (_dir, pool) = setup().await;
    add_release(&pool, FIRST).await;
    let upce = Barcode::new(Symbology::UpcE, "00000116").unwrap();
    let ean8 = Barcode::new(Symbology::Ean8, "00000116").unwrap();
    let upce_choice = choice(FIRST, 700);
    let ean8_choice = choice(FIRST, 750);
    save_mapping(&pool, &mapping(&upce, upce_choice))
        .await
        .unwrap();
    assert_eq!(
        lookup(&pool, &ean8).await.unwrap().matches,
        CatalogMatches::Unknown
    );
    assert!(entry_choices(&pool, &ean8).await.unwrap().is_empty());
    save_mapping(&pool, &mapping(&ean8, ean8_choice))
        .await
        .unwrap();
    for (scanned, expected) in [(&upce, upce_choice), (&ean8, ean8_choice)] {
        let result = lookup(&pool, scanned).await.unwrap();
        assert_eq!(result.matches, CatalogMatches::Single(expected));
        assert_eq!(result.scanned, scanned);
        assert_eq!(
            entry_choice_keys(&entry_choices(&pool, scanned).await.unwrap()),
            [expected]
        );
    }
    pool.close().await;
}

#[tokio::test]
async fn saving_requires_an_active_release_and_retirement_hides_its_choices() {
    let (_dir, pool) = setup().await;
    let scanned = scanned_upc();
    let saved = mapping(&scanned, choice(FIRST, 750));
    assert!(matches!(
        save_mapping(&pool, &saved).await,
        Err(Error::ReleaseNotActive)
    ));
    let product = add_release(&pool, FIRST).await;
    assert_eq!(
        lookup(&pool, &scanned).await.unwrap().matches,
        CatalogMatches::Unknown
    );
    save_mapping(&pool, &saved).await.unwrap();

    let retired = change_release(&pool, FIRST, product.revision, ReleaseChange::Archive)
        .await
        .unwrap();
    assert_eq!(
        lookup(&pool, &scanned).await.unwrap().matches,
        CatalogMatches::Unknown
    );
    assert!(entry_choices(&pool, &scanned).await.unwrap().is_empty());
    let extra = mapping(&scanned, choice(FIRST, 1000));
    for mapping in [&saved, &extra] {
        assert!(matches!(
            save_mapping(&pool, mapping).await,
            Err(Error::ReleaseNotActive)
        ));
    }
    let restored = change_release(&pool, FIRST, retired.revision, ReleaseChange::Restore)
        .await
        .unwrap();
    assert_eq!(
        lookup(&pool, &scanned).await.unwrap().matches,
        CatalogMatches::Single(saved.choice)
    );
    assert_eq!(
        entry_choices(&pool, &scanned).await.unwrap(),
        [EntryChoice {
            release_id: FIRST,
            revision: restored.revision,
            name: product.details.name,
            brand: None,
            package_ml: saved.choice.package_ml,
        }]
    );
    pool.close().await;
}

#[tokio::test]
async fn lookup_returns_all_256_active_choices_or_errors_without_truncating() {
    let (_dir, pool) = setup().await;
    let extra_release = add_release(&pool, FIRST).await;
    add_release(&pool, SECOND).await;
    let scanned = scanned_upc();
    let expected: Vec<_> = (1..=256).map(|ml| choice(SECOND, ml)).collect();
    for &choice in expected.iter().rev() {
        save_mapping(&pool, &mapping(&scanned, choice))
            .await
            .unwrap();
    }
    assert_eq!(
        lookup(&pool, &scanned).await.unwrap().matches,
        CatalogMatches::Ambiguous(expected.clone()),
    );
    let at_limit = entry_choices(&pool, &scanned).await.unwrap();
    assert_eq!(entry_choice_keys(&at_limit), expected);

    save_mapping(&pool, &mapping(&scanned, choice(FIRST, 750)))
        .await
        .unwrap();
    assert!(matches!(
        lookup(&pool, &scanned).await,
        Err(Error::TooManyChoices)
    ));
    assert!(matches!(
        entry_choices(&pool, &scanned).await,
        Err(Error::TooManyChoices)
    ));
    // Retired rows sort before the active ones and must not consume the limit.
    save_mapping(&pool, &mapping(&scanned, choice(FIRST, 1000)))
        .await
        .unwrap();
    change_release(&pool, FIRST, extra_release.revision, ReleaseChange::Archive)
        .await
        .unwrap();
    assert_eq!(
        lookup(&pool, &scanned).await.unwrap().matches,
        CatalogMatches::Ambiguous(expected)
    );
    assert_eq!(entry_choices(&pool, &scanned).await.unwrap(), at_limit);
    pool.close().await;
}
