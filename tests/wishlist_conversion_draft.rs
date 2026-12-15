//! F09/F16: draft-name conversion is atomic and survives independent recovery.
use caskhead::{
    application::{
        ConversionTarget, InventoryError, add_wish, bottle, convert_wish, converted_bottle,
        create_bottle, create_release, release, wish,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleStatus, Price, ReleaseDetails, ReleaseId,
        WishId, WishPriority, WishTarget, WishlistDraft,
    },
    storage,
};

const WISH: WishId = WishId([1; 16]);
const UNKNOWN: WishId = WishId([2; 16]);
const NEW_RELEASE: ReleaseId = ReleaseId([3; 16]);
const EXISTING: ReleaseId = ReleaseId([4; 16]);
const NEW_BOTTLE: BottleId = BottleId([5; 16]);
const EXISTING_BOTTLE: BottleId = BottleId([6; 16]);
const NAME: &str = "  Café / Batch 01  ";

fn draft() -> WishlistDraft {
    WishlistDraft {
        target: WishTarget::DraftName(NAME.into()),
        priority: WishPriority::High,
        target_price: Some(Price {
            minor: 12345,
            currency: "EUR".into(),
        }),
        rarity: Some("  Limited  ".into()),
        date: Some("2024-02-29".into()),
        notes: Some("Synthetic\nnotes".into()),
        links: vec![
            "https://example.invalid/item?q=one%20two#detail".into(),
            "http://example.invalid:8080/other".into(),
        ],
    }
}

fn contents() -> BottleContents {
    BottleContents::new(700, 500, BottleStatus::Opened).unwrap()
}

fn purchase() -> Acquisition {
    Acquisition {
        purchase_date: Some("2025-03-01".into()),
        cost: Some(Price {
            minor: 9876,
            currency: "USD".into(),
        }),
        location: Some("Synthetic shelf".into()),
    }
}

async fn setup() -> (tempfile::TempDir, sqlx::SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    add_wish(&pool, WISH, draft()).await.unwrap();
    (dir, pool)
}

#[tokio::test]
async fn draft_rejects_existing_target_and_unknown_wish_is_missing() {
    let (_dir, pool) = setup().await;
    create_release(
        &pool,
        EXISTING,
        &ReleaseDetails {
            name: "Original".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        converted_bottle(&pool, UNKNOWN).await,
        Err(InventoryError::Missing)
    ));
    assert!(matches!(
        convert_wish(
            &pool,
            UNKNOWN,
            ConversionTarget::New {
                release_id: NEW_RELEASE
            },
            NEW_BOTTLE,
            contents(),
            purchase()
        )
        .await,
        Err(InventoryError::Missing)
    ));
    assert!(matches!(
        convert_wish(
            &pool,
            WISH,
            ConversionTarget::Existing {
                release_id: EXISTING,
                revision: 1
            },
            NEW_BOTTLE,
            contents(),
            purchase()
        )
        .await,
        Err(InventoryError::Conflict)
    ));
    assert_eq!(converted_bottle(&pool, WISH).await.unwrap(), None);
    assert_eq!(wish(&pool, WISH).await.unwrap(), draft());
    assert!(matches!(
        bottle(&pool, NEW_BOTTLE).await,
        Err(InventoryError::Missing)
    ));
    assert_eq!(
        release(&pool, EXISTING).await.unwrap().details.name,
        "Original"
    );
    pool.close().await;
}

#[tokio::test]
async fn bottle_id_collision_rolls_back_new_release_and_conversion() {
    let (_dir, pool) = setup().await;
    create_release(
        &pool,
        EXISTING,
        &ReleaseDetails {
            name: "Original".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let original = create_bottle(&pool, EXISTING_BOTTLE, EXISTING, contents(), purchase())
        .await
        .unwrap();
    assert!(matches!(
        convert_wish(
            &pool,
            WISH,
            ConversionTarget::New {
                release_id: NEW_RELEASE
            },
            EXISTING_BOTTLE,
            contents(),
            purchase()
        )
        .await,
        Err(InventoryError::Conflict)
    ));
    assert!(matches!(
        release(&pool, NEW_RELEASE).await,
        Err(InventoryError::Missing)
    ));
    assert_eq!(bottle(&pool, EXISTING_BOTTLE).await.unwrap(), original);
    assert_eq!(wish(&pool, WISH).await.unwrap(), draft());
    assert_eq!(converted_bottle(&pool, WISH).await.unwrap(), None);
    // The same wish remains usable after the failed transaction.
    convert_wish(
        &pool,
        WISH,
        ConversionTarget::New {
            release_id: NEW_RELEASE,
        },
        NEW_BOTTLE,
        contents(),
        purchase(),
    )
    .await
    .unwrap();
    pool.close().await;
}

#[tokio::test]
async fn release_id_collision_preserves_original_and_leaves_wish_unconverted() {
    let (_dir, pool) = setup().await;
    let details = ReleaseDetails {
        name: "Unrelated original".into(),
        abv_bp: Some(4200),
        ..Default::default()
    };
    create_release(&pool, EXISTING, &details).await.unwrap();
    let original = release(&pool, EXISTING).await.unwrap();
    assert!(matches!(
        convert_wish(
            &pool,
            WISH,
            ConversionTarget::New {
                release_id: EXISTING
            },
            NEW_BOTTLE,
            contents(),
            purchase()
        )
        .await,
        Err(InventoryError::Conflict)
    ));
    assert_eq!(release(&pool, EXISTING).await.unwrap(), original);
    assert!(matches!(
        bottle(&pool, NEW_BOTTLE).await,
        Err(InventoryError::Missing)
    ));
    assert_eq!(wish(&pool, WISH).await.unwrap(), draft());
    assert_eq!(converted_bottle(&pool, WISH).await.unwrap(), None);
    pool.close().await;
}

#[tokio::test]
async fn failed_link_insert_rolls_back_both_new_records() {
    let (_dir, pool) = setup().await;
    sqlx::query(
        "CREATE TRIGGER reject_conversion BEFORE INSERT ON wishlist_conversion
         BEGIN SELECT RAISE(ABORT, 'synthetic conversion failure'); END",
    )
    .execute(&pool)
    .await
    .unwrap();
    let convert = || {
        convert_wish(
            &pool,
            WISH,
            ConversionTarget::New {
                release_id: NEW_RELEASE,
            },
            NEW_BOTTLE,
            contents(),
            purchase(),
        )
    };
    assert!(matches!(convert().await, Err(InventoryError::Storage(_))));
    assert!(matches!(
        release(&pool, NEW_RELEASE).await,
        Err(InventoryError::Missing)
    ));
    assert!(matches!(
        bottle(&pool, NEW_BOTTLE).await,
        Err(InventoryError::Missing)
    ));
    assert_eq!(converted_bottle(&pool, WISH).await.unwrap(), None);
    assert_eq!(wish(&pool, WISH).await.unwrap(), draft());

    sqlx::query("DROP TRIGGER reject_conversion")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(convert().await.unwrap().id, NEW_BOTTLE);
    pool.close().await;
}

#[tokio::test]
async fn conversion_preserves_exact_name_wish_and_acquisition_after_restart_and_zip_recovery() {
    let (root, pool) = setup().await;
    let saved = convert_wish(
        &pool,
        WISH,
        ConversionTarget::New {
            release_id: NEW_RELEASE,
        },
        NEW_BOTTLE,
        contents(),
        purchase(),
    )
    .await
    .unwrap();
    assert_eq!(saved.id, NEW_BOTTLE);
    assert_eq!(saved.release_id, NEW_RELEASE);
    assert_eq!(saved.contents, contents());
    assert_eq!(saved.acquisition, purchase());
    assert_eq!(
        release(&pool, NEW_RELEASE).await.unwrap().details.name,
        NAME
    );
    assert_eq!(wish(&pool, WISH).await.unwrap(), draft());
    assert_eq!(
        converted_bottle(&pool, WISH).await.unwrap(),
        Some(NEW_BOTTLE)
    );
    // A replay with fresh IDs is still a duplicate conversion, not another bottle.
    let other_release = ReleaseId([7; 16]);
    let other_bottle = BottleId([8; 16]);
    assert!(matches!(
        convert_wish(
            &pool,
            WISH,
            ConversionTarget::New {
                release_id: other_release
            },
            other_bottle,
            contents(),
            purchase()
        )
        .await,
        Err(InventoryError::Conflict)
    ));
    assert!(matches!(
        release(&pool, other_release).await,
        Err(InventoryError::Missing)
    ));
    assert!(matches!(
        bottle(&pool, other_bottle).await,
        Err(InventoryError::Missing)
    ));
    pool.close().await;

    let pool = storage::open(root.path()).await.unwrap();
    assert_eq!(wish(&pool, WISH).await.unwrap(), draft());
    assert_eq!(
        converted_bottle(&pool, WISH).await.unwrap(),
        Some(NEW_BOTTLE)
    );
    assert_eq!(bottle(&pool, NEW_BOTTLE).await.unwrap(), saved);
    assert_eq!(
        release(&pool, NEW_RELEASE).await.unwrap().details.name,
        NAME
    );
    let archive_dir = tempfile::tempdir().unwrap();
    let archive = archive_dir.path().join("independent.zip");
    storage::backup_zip(&pool, &archive).await.unwrap();
    pool.close().await;
    // Recovery must not depend on the original database remaining available.
    root.close().unwrap();
    let scratch = storage::restore_scratch(&archive, archive_dir.path())
        .await
        .unwrap();
    let recovered = storage::open_current_read_only(scratch.path())
        .await
        .unwrap();
    assert_eq!(wish(&recovered, WISH).await.unwrap(), draft());
    assert_eq!(
        converted_bottle(&recovered, WISH).await.unwrap(),
        Some(NEW_BOTTLE)
    );
    assert_eq!(bottle(&recovered, NEW_BOTTLE).await.unwrap(), saved);
    assert_eq!(
        release(&recovered, NEW_RELEASE).await.unwrap().details.name,
        NAME
    );
    recovered.close().await;
    scratch.close().unwrap();
}
