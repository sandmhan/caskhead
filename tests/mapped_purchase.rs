//! Mapped purchases against the migrated SQLite schema.

use std::num::NonZeroU32;

use caskhead::{
    application::{
        InventoryError, ReleaseChange, bottle, change_release, create_mapped_bottle,
        create_release, release,
    },
    domain::{
        Acquisition, Barcode, BottleContents, BottleId, BottleStatus, Release, ReleaseDetails,
        ReleaseId, Symbology,
        catalog_matches::{CatalogChoice, CatalogMapping},
    },
    storage::{self, barcodes::save_mapping},
};
use sqlx::SqlitePool;

const FIRST: ReleaseId = ReleaseId([1; 16]);
const SECOND: ReleaseId = ReleaseId([2; 16]);
const DRAFT: BottleId = BottleId(0x00000000_0000_4000_8000_000000000001_u128.to_be_bytes());

fn mapping(format: Symbology, digits: &str, release_id: ReleaseId, ml: u32) -> CatalogMapping {
    CatalogMapping {
        barcode: Barcode::new(format, digits).unwrap(),
        choice: CatalogChoice {
            release_id,
            package_ml: NonZeroU32::new(ml).unwrap(),
        },
    }
}

async fn setup() -> (tempfile::TempDir, SqlitePool, [Release; 2]) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let first = add_release(&pool, FIRST, "Synthetic rye").await;
    let second = add_release(&pool, SECOND, "Synthetic malt").await;
    (dir, pool, [first, second])
}

async fn add_release(pool: &SqlitePool, id: ReleaseId, name: &str) -> Release {
    create_release(
        pool,
        id,
        &ReleaseDetails {
            name: name.into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

async fn mapping_rows(pool: &SqlitePool) -> Vec<(String, [u8; 16], i64)> {
    sqlx::query_as("SELECT gtin14, release_id, package_ml FROM barcode ORDER BY 1, 2, 3")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn assert_inventory_counts(pool: &SqlitePool, expected: (i64, i64)) {
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM bottle), (SELECT count(*) FROM bottle_history)",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(expected, counts);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM release")
            .fetch_one(pool)
            .await
            .unwrap(),
        2
    );
}

#[tokio::test]
async fn exact_ambiguous_choice_accepts_equivalent_scan_and_replay_conflicts() {
    let (dir, pool, [first, second]) = setup().await;
    for saved in [
        mapping(Symbology::UpcA, "012000003455", FIRST, 700),
        mapping(Symbology::UpcA, "012000003455", FIRST, 750),
        mapping(Symbology::UpcA, "012000003455", SECOND, 750),
    ] {
        save_mapping(&pool, &saved).await.unwrap();
    }
    let before = mapping_rows(&pool).await;
    let selected = mapping(Symbology::UpcE, "01234505", FIRST, 750);
    let acquisition = Acquisition {
        location: Some("Reviewed shelf".into()),
        ..Default::default()
    };
    let save =
        || create_mapped_bottle(&pool, DRAFT, &selected, first.revision, acquisition.clone());
    let (a, b) = tokio::join!(save(), save());
    let saved = match (a, b) {
        (Ok(saved), Err(InventoryError::Conflict)) | (Err(InventoryError::Conflict), Ok(saved)) => {
            saved
        }
        other => panic!("expected one new bottle and one replay conflict, got {other:?}"),
    };
    assert_eq!(saved.id, DRAFT);
    assert_eq!(saved.release_id, FIRST);
    assert_eq!(saved.revision, 1);
    assert!(!saved.archived);
    assert_eq!(
        saved.contents,
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap()
    );
    assert_eq!(saved.acquisition, acquisition);

    pool.close().await;
    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(bottle(&pool, DRAFT).await.unwrap(), saved);
    assert_eq!(release(&pool, FIRST).await.unwrap(), first);
    assert_eq!(release(&pool, SECOND).await.unwrap(), second);
    assert_eq!(mapping_rows(&pool).await, before);
    assert_inventory_counts(&pool, (1, 0)).await;
    pool.close().await;
}

#[tokio::test]
async fn wrong_gtin_size_or_release_never_creates_or_learns_a_mapping() {
    let (_dir, pool, [first, second]) = setup().await;
    for saved in [
        mapping(Symbology::UpcE, "00000116", FIRST, 750),
        mapping(Symbology::UpcE, "00000116", SECOND, 700),
        mapping(Symbology::Ean8, "00000116", FIRST, 700),
    ] {
        save_mapping(&pool, &saved).await.unwrap();
    }
    let before = mapping_rows(&pool).await;
    for (selection, revision) in [
        // The size exists for this release, but only under another GTIN.
        (
            mapping(Symbology::UpcE, "00000116", FIRST, 700),
            first.revision,
        ),
        // Both release and size are choices, but not as a pair.
        (
            mapping(Symbology::UpcE, "00000116", SECOND, 750),
            second.revision,
        ),
        // The exact digits can have a different GTIN in another symbology.
        (
            mapping(Symbology::Ean8, "00000116", FIRST, 750),
            first.revision,
        ),
        (
            mapping(Symbology::UpcE, "00000116", ReleaseId([3; 16]), 750),
            1,
        ),
        (
            mapping(Symbology::UpcE, "01234505", FIRST, 750),
            first.revision,
        ),
    ] {
        assert!(
            matches!(
                create_mapped_bottle(&pool, DRAFT, &selection, revision, Acquisition::default())
                    .await,
                Err(InventoryError::Conflict)
            ),
            "unexpected outcome for {selection:?}"
        );
    }
    assert_inventory_counts(&pool, (0, 0)).await;
    assert_eq!(mapping_rows(&pool).await, before);
    assert_eq!(release(&pool, FIRST).await.unwrap(), first);
    assert_eq!(release(&pool, SECOND).await.unwrap(), second);
    pool.close().await;
}

#[tokio::test]
async fn mapped_purchase_rejects_retired_and_stale_release_even_after_restore() {
    let (_dir, pool, [first, second]) = setup().await;
    let selected = mapping(Symbology::UpcE, "01234505", FIRST, 700);
    save_mapping(&pool, &selected).await.unwrap();
    let before = mapping_rows(&pool).await;
    let save =
        |revision| create_mapped_bottle(&pool, DRAFT, &selected, revision, Acquisition::default());

    let retired = change_release(&pool, FIRST, first.revision, ReleaseChange::Archive)
        .await
        .unwrap();
    assert!(matches!(
        save(retired.revision).await,
        Err(InventoryError::Archived)
    ));
    let restored = change_release(&pool, FIRST, retired.revision, ReleaseChange::Restore)
        .await
        .unwrap();
    assert!(matches!(
        save(first.revision).await,
        Err(InventoryError::Conflict)
    ));
    assert_inventory_counts(&pool, (0, 0)).await;

    let invalid = Acquisition {
        location: Some(" ".into()),
        ..Default::default()
    };
    assert!(matches!(
        create_mapped_bottle(&pool, DRAFT, &selected, restored.revision, invalid).await,
        Err(InventoryError::Invalid("location"))
    ));
    assert_inventory_counts(&pool, (0, 0)).await;
    assert_eq!(save(restored.revision).await.unwrap().release_id, FIRST);
    assert_inventory_counts(&pool, (1, 0)).await;
    assert_eq!(mapping_rows(&pool).await, before);
    assert_eq!(release(&pool, FIRST).await.unwrap(), restored);
    assert_eq!(release(&pool, SECOND).await.unwrap(), second);
    pool.close().await;
}
