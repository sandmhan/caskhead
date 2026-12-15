//! F09, F16: private wishes survive restart and independent ZIP recovery.

use caskhead::{
    application::{
        InventoryError, ReleaseChange, add_wish, change_release, create_release, release, wish,
    },
    domain::{
        Price, Release, ReleaseDetails, ReleaseId, WishId, WishPriority, WishTarget, WishlistDraft,
    },
    storage,
};
use sqlx::SqlitePool;
use tempfile::tempdir;

const PRODUCT: ReleaseId = ReleaseId([1; 16]);
const UNKNOWN_RELEASE: ReleaseId = ReleaseId([2; 16]);
const UNPRICED: WishId = WishId([3; 16]);
const ZERO: WishId = WishId([4; 16]);
const DRAFT: WishId = WishId([5; 16]);
const REJECTED: WishId = WishId([6; 16]);

async fn create_product(pool: &SqlitePool) -> Release {
    create_release(
        pool,
        PRODUCT,
        &ReleaseDetails {
            name: "Synthetic rye".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

fn unpriced_wish() -> WishlistDraft {
    WishlistDraft {
        target: WishTarget::Release(PRODUCT),
        priority: WishPriority::Low,
        target_price: None,
        rarity: None,
        date: None,
        notes: None,
        links: vec![],
    }
}

fn zero_price_wish() -> WishlistDraft {
    let reference = "https://Z.example.invalid:8443/é/@batch?q=one%20two#detail";
    WishlistDraft {
        priority: WishPriority::Normal,
        target_price: Some(Price {
            minor: 0,
            currency: "USD".into(),
        }),
        rarity: Some("  Limited batch  ".into()),
        date: Some("2024-02-29".into()),
        notes: Some("Café sample\nSecond line".into()),
        // Keep the non-sorted order, duplicate and exact reference text.
        links: vec![
            reference.into(),
            "http://a.example.invalid/item?batch=001".into(),
            reference.into(),
        ],
        ..unpriced_wish()
    }
}

fn named_wish() -> WishlistDraft {
    WishlistDraft {
        target: WishTarget::DraftName("  Café / Batch 01  ".into()),
        priority: WishPriority::High,
        target_price: Some(Price {
            minor: 12345,
            currency: "EUR".into(),
        }),
        links: vec!["https://draft.example.invalid/#label".into()],
        ..unpriced_wish()
    }
}

async fn save_wishes(pool: &SqlitePool, entries: &[(WishId, WishlistDraft)]) {
    for (id, draft) in entries {
        add_wish(pool, *id, draft.clone()).await.unwrap();
    }
}

async fn assert_wishes(pool: &SqlitePool, entries: &[(WishId, WishlistDraft)]) {
    for (id, expected) in entries {
        assert_eq!(&wish(pool, *id).await.unwrap(), expected, "wish {id:?}");
    }
}

fn wishes() -> [(WishId, WishlistDraft); 3] {
    [
        (UNPRICED, unpriced_wish()),
        (ZERO, zero_price_wish()),
        (DRAFT, named_wish()),
    ]
}

#[tokio::test]
async fn wishes_keep_both_targets_prices_priorities_and_inert_links_across_restart() {
    let live = tempdir().unwrap();
    let pool = storage::open(live.path()).await.unwrap();
    let product = create_product(&pool).await;
    let entries = wishes();
    save_wishes(&pool, &entries).await;
    pool.close().await;

    let pool = storage::open(live.path()).await.unwrap();
    assert_wishes(&pool, &entries).await;
    assert_eq!(release(&pool, PRODUCT).await.unwrap(), product);
    pool.close().await;
}

#[tokio::test]
async fn rejected_writes_leave_no_wish_and_retirement_keeps_existing_wishes_readable() {
    let live = tempdir().unwrap();
    let pool = storage::open(live.path()).await.unwrap();
    let product = create_product(&pool).await;
    assert!(matches!(
        wish(&pool, REJECTED).await,
        Err(InventoryError::Missing)
    ));

    let missing_target = WishlistDraft {
        target: WishTarget::Release(UNKNOWN_RELEASE),
        ..zero_price_wish()
    };
    assert!(matches!(
        add_wish(&pool, REJECTED, missing_target).await,
        Err(InventoryError::Missing)
    ));
    assert!(matches!(
        wish(&pool, REJECTED).await,
        Err(InventoryError::Missing)
    ));

    let mut bad_links = named_wish();
    bad_links.links.push("file:///synthetic-reference".into());
    let bad_currency = WishlistDraft {
        target_price: Some(Price {
            minor: 0,
            currency: "ZZZ".into(),
        }),
        ..named_wish()
    };
    for (draft, field) in [(bad_links, "links"), (bad_currency, "target_price")] {
        assert!(matches!(
            add_wish(&pool, REJECTED, draft).await,
            Err(InventoryError::Invalid(actual)) if actual == field
        ));
        assert!(matches!(
            wish(&pool, REJECTED).await,
            Err(InventoryError::Missing)
        ));
    }

    let original = zero_price_wish();
    add_wish(&pool, ZERO, original.clone()).await.unwrap();
    assert!(matches!(
        add_wish(&pool, ZERO, named_wish()).await,
        Err(InventoryError::Conflict)
    ));
    assert_eq!(wish(&pool, ZERO).await.unwrap(), original);

    change_release(&pool, PRODUCT, product.revision, ReleaseChange::Archive)
        .await
        .unwrap();
    assert!(matches!(
        add_wish(&pool, REJECTED, unpriced_wish()).await,
        Err(InventoryError::Archived)
    ));
    assert!(matches!(
        wish(&pool, REJECTED).await,
        Err(InventoryError::Missing)
    ));
    assert_eq!(wish(&pool, ZERO).await.unwrap(), original);
    pool.close().await;
}

#[tokio::test]
async fn a_failed_link_write_leaves_no_wish_and_the_id_can_be_reused() {
    let live = tempdir().unwrap();
    let pool = storage::open(live.path()).await.unwrap();
    sqlx::query(
        "CREATE TRIGGER reject_second_link BEFORE INSERT ON wishlist_link WHEN NEW.position = 1
         BEGIN SELECT RAISE(ABORT, 'synthetic link failure'); END",
    )
    .execute(&pool)
    .await
    .unwrap();
    let draft = WishlistDraft {
        links: vec![
            "https://example.invalid/first".into(),
            "https://example.invalid/second".into(),
        ],
        ..named_wish()
    };
    assert!(matches!(
        add_wish(&pool, DRAFT, draft.clone()).await,
        Err(InventoryError::Storage(_))
    ));
    assert!(matches!(
        wish(&pool, DRAFT).await,
        Err(InventoryError::Missing)
    ));
    let links: i64 = sqlx::query_scalar("SELECT count(*) FROM wishlist_link")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(links, 0);

    sqlx::query("DROP TRIGGER reject_second_link")
        .execute(&pool)
        .await
        .unwrap();
    add_wish(&pool, DRAFT, draft.clone()).await.unwrap();
    assert_eq!(wish(&pool, DRAFT).await.unwrap(), draft);
    pool.close().await;
}

#[tokio::test]
async fn wishes_including_a_retired_release_survive_scratch_restore_without_source() {
    let live = tempdir().unwrap();
    let pool = storage::open(live.path()).await.unwrap();
    let product = create_product(&pool).await;
    let entries = wishes();
    save_wishes(&pool, &entries).await;
    let retired = change_release(&pool, PRODUCT, product.revision, ReleaseChange::Archive)
        .await
        .unwrap();
    assert!(retired.archived);

    let parent = tempdir().unwrap();
    let zip = parent.path().join("wishes.zip");
    storage::backup_zip(&pool, &zip).await.unwrap();
    pool.close().await;
    live.close().unwrap();

    let scratch = storage::restore_scratch(&zip, parent.path()).await.unwrap();
    let copy = storage::open_current_read_only(scratch.path())
        .await
        .unwrap();
    assert_eq!(release(&copy, PRODUCT).await.unwrap(), retired);
    assert_wishes(&copy, &entries).await;
    copy.close().await;
}
