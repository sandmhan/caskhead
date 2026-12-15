//! #11 (F09/F16): convert a catalog wish into exactly one owned purchase.

use caskhead::{
    application::{
        BottleChange, ConversionTarget, InventoryError, ReleaseChange, add_wish, bottle,
        change_bottle, change_release, convert_wish, converted_bottle, create_bottle,
        create_release, release, wish,
    },
    domain::{
        Acquisition, Bottle, BottleContents, BottleId, BottleStatus, Price, Release,
        ReleaseDetails, ReleaseId, WishId, WishPriority, WishTarget, WishlistDraft,
    },
    storage,
};
use sqlx::SqlitePool;
use tempfile::{TempDir, tempdir};

const fn synthetic_uuid(suffix: u8) -> [u8; 16] {
    (0x0000_0000_0000_4000_8000_0000_0000_0000_u128 | suffix as u128).to_be_bytes()
}

const RELEASE: ReleaseId = ReleaseId(synthetic_uuid(1));
const OTHER_RELEASE: ReleaseId = ReleaseId(synthetic_uuid(2));
const WISH: WishId = WishId(synthetic_uuid(3));
const FIRST: BottleId = BottleId(synthetic_uuid(4));
const SECOND: BottleId = BottleId(synthetic_uuid(5));
const UNUSED_RELEASE: ReleaseId = ReleaseId(synthetic_uuid(6));

async fn setup() -> (TempDir, SqlitePool, Release) {
    let dir = tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let catalog = create_release(
        &pool,
        RELEASE,
        &ReleaseDetails {
            name: "Synthetic rye".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    (dir, pool, catalog)
}

async fn record_wish(pool: &SqlitePool) -> WishlistDraft {
    let draft = WishlistDraft {
        target: WishTarget::Release(RELEASE),
        priority: WishPriority::High,
        target_price: Some(Price {
            minor: 6500,
            currency: "EUR".into(),
        }),
        rarity: Some("Seasonal".into()),
        date: Some("2024-02-29".into()),
        notes: Some("Synthetic wishlist note\nSecond line".into()),
        links: vec!["https://example.invalid/rye".into()],
    };
    add_wish(pool, WISH, draft.clone()).await.unwrap();
    draft
}

fn existing(catalog: &Release) -> ConversionTarget {
    ConversionTarget::Existing {
        release_id: catalog.id,
        revision: catalog.revision,
    }
}

fn contents() -> BottleContents {
    BottleContents::new(700, 700, BottleStatus::Sealed).unwrap()
}

fn purchase() -> Acquisition {
    Acquisition {
        purchase_date: Some("2024-03-02".into()),
        cost: Some(Price {
            minor: 4200,
            currency: "USD".into(),
        }),
        location: Some("Synthetic cabinet".into()),
    }
}

async fn assert_bottle_count(pool: &SqlitePool, expected: i64) {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(count, expected);
}

async fn assert_unconverted(pool: &SqlitePool, original: &WishlistDraft) {
    assert_eq!(converted_bottle(pool, WISH).await.unwrap(), None);
    assert_eq!(&wish(pool, WISH).await.unwrap(), original);
}

async fn assert_converted(pool: &SqlitePool, original: &WishlistDraft, saved: &Bottle) {
    assert_eq!(converted_bottle(pool, WISH).await.unwrap(), Some(saved.id));
    assert_eq!(&wish(pool, WISH).await.unwrap(), original);
    assert_eq!(&bottle(pool, saved.id).await.unwrap(), saved);
}

#[tokio::test]
async fn exact_release_and_revision_save_actual_purchase_and_replay_conflicts() {
    let (_dir, pool, catalog) = setup().await;
    let original = record_wish(&pool).await;
    assert_unconverted(&pool, &original).await;

    let convert = |id| convert_wish(&pool, WISH, existing(&catalog), id, contents(), purchase());
    let saved = convert(FIRST).await.unwrap();
    assert_eq!(
        saved,
        Bottle {
            id: FIRST,
            release_id: RELEASE,
            contents: contents(),
            // Actual purchase is USD, not the EUR target; no date or price is copied.
            acquisition: purchase(),
            revision: 1,
            archived: false,
        }
    );
    for id in [FIRST, SECOND] {
        assert!(matches!(convert(id).await, Err(InventoryError::Conflict)));
    }
    assert_converted(&pool, &original, &saved).await;
    assert_bottle_count(&pool, 1).await;
    assert_eq!(release(&pool, RELEASE).await.unwrap(), catalog);
    pool.close().await;
}

#[tokio::test]
async fn archiving_the_purchase_does_not_reopen_the_wish() {
    let (_dir, pool, catalog) = setup().await;
    let original = record_wish(&pool).await;
    let buy = |id| convert_wish(&pool, WISH, existing(&catalog), id, contents(), purchase());
    let saved = buy(FIRST).await.unwrap();
    let archived = change_bottle(&pool, FIRST, saved.revision, BottleChange::Archive)
        .await
        .unwrap();
    assert!(archived.archived);
    assert!(matches!(buy(SECOND).await, Err(InventoryError::Conflict)));
    assert_converted(&pool, &original, &archived).await;
    assert_bottle_count(&pool, 1).await;
    pool.close().await;
}

#[tokio::test]
async fn unknown_wish_is_missing_not_unconverted() {
    let (_dir, pool, catalog) = setup().await;
    assert!(matches!(
        converted_bottle(&pool, WISH).await,
        Err(InventoryError::Missing)
    ));
    let result = convert_wish(
        &pool,
        WISH,
        existing(&catalog),
        FIRST,
        contents(),
        purchase(),
    )
    .await;
    assert!(matches!(result, Err(InventoryError::Missing)));
    assert!(matches!(
        wish(&pool, WISH).await,
        Err(InventoryError::Missing)
    ));
    assert_bottle_count(&pool, 0).await;
    pool.close().await;
}

#[tokio::test]
async fn catalog_wish_rejects_a_different_release_even_with_the_same_name_and_revision() {
    let (_dir, pool, catalog) = setup().await;
    let original = record_wish(&pool).await;
    let other = create_release(&pool, OTHER_RELEASE, &catalog.details)
        .await
        .unwrap();
    assert_eq!(other.revision, catalog.revision);
    for wrong in [
        existing(&other),
        ConversionTarget::New {
            release_id: UNUSED_RELEASE,
        },
    ] {
        assert!(matches!(
            convert_wish(&pool, WISH, wrong, FIRST, contents(), purchase()).await,
            Err(InventoryError::Conflict)
        ));
        assert_unconverted(&pool, &original).await;
        assert_bottle_count(&pool, 0).await;
    }
    assert!(matches!(
        release(&pool, UNUSED_RELEASE).await,
        Err(InventoryError::Missing)
    ));
    pool.close().await;
}

#[tokio::test]
async fn archive_blocks_conversion_and_restore_does_not_make_a_stale_revision_current() {
    let (_dir, pool, catalog) = setup().await;
    let original = record_wish(&pool).await;
    let archived = change_release(&pool, RELEASE, catalog.revision, ReleaseChange::Archive)
        .await
        .unwrap();
    let convert = |target| {
        convert_wish(
            &pool,
            WISH,
            target,
            FIRST,
            contents(),
            Acquisition::default(),
        )
    };
    assert!(matches!(
        convert(existing(&archived)).await,
        Err(InventoryError::Archived)
    ));
    assert_unconverted(&pool, &original).await;
    assert_bottle_count(&pool, 0).await;

    let restored = change_release(&pool, RELEASE, archived.revision, ReleaseChange::Restore)
        .await
        .unwrap();
    assert!(matches!(
        convert(existing(&catalog)).await,
        Err(InventoryError::Conflict)
    ));
    assert_unconverted(&pool, &original).await;
    assert_bottle_count(&pool, 0).await;

    let saved = convert(existing(&restored)).await.unwrap();
    // An unknown actual cost stays unknown even when the wish has a target price.
    assert_eq!(saved.acquisition, Acquisition::default());
    assert_converted(&pool, &original, &saved).await;
    assert_bottle_count(&pool, 1).await;
    assert_eq!(release(&pool, RELEASE).await.unwrap(), restored);
    pool.close().await;
}

#[tokio::test]
async fn occupied_bottle_uuid_cannot_consume_the_wish_or_replace_a_purchase() {
    let (_dir, pool, catalog) = setup().await;
    let original = record_wish(&pool).await;
    let occupied = create_bottle(&pool, FIRST, RELEASE, contents(), Acquisition::default())
        .await
        .unwrap();
    let convert = |id| convert_wish(&pool, WISH, existing(&catalog), id, contents(), purchase());
    assert!(matches!(
        convert(FIRST).await,
        Err(InventoryError::Conflict)
    ));
    assert_unconverted(&pool, &original).await;
    assert_bottle_count(&pool, 1).await;
    assert_eq!(bottle(&pool, FIRST).await.unwrap(), occupied);

    let saved = convert(SECOND).await.unwrap();
    assert_eq!(saved.id, SECOND);
    assert_converted(&pool, &original, &saved).await;
    assert_bottle_count(&pool, 2).await;
    assert_eq!(bottle(&pool, FIRST).await.unwrap(), occupied);
    pool.close().await;
}

#[tokio::test]
async fn competing_purchases_leave_one_winner_and_its_wish_survives_zip_recovery() {
    let (live, pool, catalog) = setup().await;
    let original = record_wish(&pool).await;
    // Distinct IDs ensure a bottle UUID constraint alone cannot settle the race.
    let convert = |id| convert_wish(&pool, WISH, existing(&catalog), id, contents(), purchase());
    let (first, second) = tokio::join!(convert(FIRST), convert(SECOND));
    let (saved, winner) = match (first, second) {
        (Ok(saved), Err(InventoryError::Conflict)) => (saved, FIRST),
        (Err(InventoryError::Conflict), Ok(saved)) => (saved, SECOND),
        other => panic!("expected one purchase and one conflict, got {other:?}"),
    };
    assert_eq!(saved.id, winner);
    assert_converted(&pool, &original, &saved).await;
    assert_bottle_count(&pool, 1).await;

    let parent = tempdir().unwrap();
    let zip = parent.path().join("wishlist.zip");
    storage::backup_zip(&pool, &zip).await.unwrap();
    pool.close().await;
    live.close().unwrap();

    let scratch = storage::restore_scratch(&zip, parent.path()).await.unwrap();
    let copy = storage::open_current_read_only(scratch.path())
        .await
        .unwrap();
    assert_converted(&copy, &original, &saved).await;
    assert_bottle_count(&copy, 1).await;
    assert_eq!(release(&copy, RELEASE).await.unwrap(), catalog);
    copy.close().await;
}
