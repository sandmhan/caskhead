//! Bottle use cases with real transactions, history triggers and a cold reopen.
use caskhead::{
    application::{
        BottleChange, InventoryError, ReleaseChange, bottle, bottle_revision, change_bottle,
        change_release, create_bottle, create_release, duplicate_bottle,
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleStatus, ContentsError, Price, ReleaseDetails,
        ReleaseId,
    },
    storage,
};

const PRODUCT: ReleaseId = ReleaseId(0x4216a803_f80e_46b1_8b70_f45356a22103_u128.to_be_bytes());
const FIRST: BottleId = BottleId(0x3216a803_f80e_46b1_8b70_f45356a22101_u128.to_be_bytes());
const SECOND: BottleId = BottleId(0x3216a803_f80e_46b1_8b70_f45356a22102_u128.to_be_bytes());

fn purchase(minor: i64) -> Acquisition {
    Acquisition {
        purchase_date: Some("2024-02-29".into()),
        cost: Some(Price {
            minor,
            currency: "USD".into(),
        }),
        location: Some("Shelf A".into()),
    }
}

async fn setup() -> (tempfile::TempDir, sqlx::SqlitePool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let release = ReleaseDetails {
        name: "Sample".into(),
        ..Default::default()
    };
    create_release(&pool, PRODUCT, &release).await.unwrap();
    let contents = BottleContents::new(750, 750, BottleStatus::Sealed).unwrap();
    let saved = create_bottle(&pool, FIRST, PRODUCT, contents, purchase(3400))
        .await
        .unwrap();
    assert_eq!(saved.revision, 1);
    assert_eq!(saved.acquisition, purchase(3400));
    assert_eq!(saved.contents, contents);
    (dir, pool)
}

#[tokio::test]
async fn duplicate_is_a_new_sealed_bottle_not_a_copy_of_history() {
    let (dir, pool) = setup().await;
    change_bottle(&pool, FIRST, 1, BottleChange::Open)
        .await
        .unwrap();
    let partial = change_bottle(&pool, FIRST, 2, BottleChange::Pour(200))
        .await
        .unwrap();
    assert_eq!(partial.contents.remaining_ml(), 550);
    assert!(matches!(
        duplicate_bottle(&pool, FIRST, 2, SECOND, purchase(4600)).await,
        Err(InventoryError::Conflict)
    ));
    let second = duplicate_bottle(&pool, FIRST, 3, SECOND, purchase(4600))
        .await
        .unwrap();
    assert_eq!(second.release_id, partial.release_id);
    assert_eq!(second.id, SECOND);
    assert_eq!(
        second.contents,
        BottleContents::new(750, 750, BottleStatus::Sealed).unwrap()
    );
    assert_eq!(second.acquisition, purchase(4600));
    assert_eq!(second.revision, 1);
    assert!(matches!(
        duplicate_bottle(&pool, FIRST, 3, SECOND, purchase(0)).await,
        Err(InventoryError::Conflict)
    ));
    let empty = change_bottle(&pool, FIRST, 3, BottleChange::Pour(550))
        .await
        .unwrap();
    assert_eq!(empty.contents.status(), BottleStatus::Finished);
    let archived = change_bottle(&pool, FIRST, 4, BottleChange::Archive)
        .await
        .unwrap();
    assert!(archived.archived);
    assert!(matches!(
        change_bottle(&pool, FIRST, 5, BottleChange::Acquisition(purchase(1))).await,
        Err(InventoryError::Archived)
    ));
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    assert_eq!(bottle(&pool, SECOND).await.unwrap(), second);
    assert_eq!(bottle(&pool, FIRST).await.unwrap(), archived);
    let restored = change_bottle(&pool, FIRST, 5, BottleChange::Restore)
        .await
        .unwrap();
    assert!(!restored.archived);
    assert_eq!(restored.acquisition, purchase(3400));
    assert_eq!(restored.contents, empty.contents);
    let history: Vec<([u8;16], i64, i64, i64)> = sqlx::query_as(
        "SELECT bottle_id, revision, remaining_ml, cost_minor FROM bottle_history ORDER BY revision")
        .fetch_all(&pool).await.unwrap();
    assert_eq!(
        history,
        [
            (FIRST.0, 1, 750, 3400),
            (FIRST.0, 2, 750, 3400),
            (FIRST.0, 3, 550, 3400),
            (FIRST.0, 4, 0, 3400),
            (FIRST.0, 5, 0, 3400)
        ]
    );
    pool.close().await;
}

#[tokio::test]
async fn revision_lookup_isolates_purchases_across_restart() {
    let (dir, pool) = setup().await;
    let first = bottle(&pool, FIRST).await.unwrap();
    let second = duplicate_bottle(&pool, FIRST, 1, SECOND, purchase(7200))
        .await
        .unwrap();
    let moved = change_bottle(
        &pool,
        FIRST,
        1,
        BottleChange::Acquisition(Acquisition::default()),
    )
    .await
    .unwrap();
    let archived = change_bottle(&pool, SECOND, 1, BottleChange::Archive)
        .await
        .unwrap();
    let restored = change_bottle(&pool, SECOND, 2, BottleChange::Restore)
        .await
        .unwrap();
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    for snapshot in [first, second, moved, archived, restored] {
        assert_eq!(
            bottle_revision(&pool, snapshot.id, snapshot.revision)
                .await
                .unwrap(),
            snapshot
        );
    }
    for rev in [0, 3] {
        assert!(matches!(
            bottle_revision(&pool, FIRST, rev).await,
            Err(InventoryError::Missing)
        ));
    }
    assert!(matches!(
        change_bottle(&pool, SECOND, 1, BottleChange::Open).await,
        Err(InventoryError::Conflict)
    ));
    pool.close().await;
}

#[tokio::test]
async fn rejected_changes_leave_bottle_untouched() {
    let (_dir, pool) = setup().await;
    let first = bottle(&pool, FIRST).await.unwrap();
    assert!(matches!(
        change_bottle(&pool, FIRST, 1, BottleChange::Pour(1)).await,
        Err(InventoryError::Contents(ContentsError::NotOpened))
    ));
    assert!(matches!(
        change_bottle(&pool, FIRST, 1, BottleChange::Acquisition(purchase(-5))).await,
        Err(InventoryError::Invalid("cost_minor"))
    ));
    assert!(matches!(
        create_bottle(&pool, SECOND, PRODUCT, first.contents, purchase(-1)).await,
        Err(InventoryError::Invalid("cost_minor"))
    ));
    change_release(&pool, PRODUCT, 1, ReleaseChange::Archive)
        .await
        .unwrap();
    assert!(matches!(
        create_bottle(&pool, SECOND, PRODUCT, first.contents, purchase(1)).await,
        Err(InventoryError::Archived)
    ));
    assert!(matches!(
        duplicate_bottle(&pool, FIRST, 1, SECOND, purchase(1)).await,
        Err(InventoryError::Archived)
    ));
    assert!(matches!(
        bottle(&pool, SECOND).await,
        Err(InventoryError::Missing)
    ));
    assert_eq!(bottle(&pool, FIRST).await.unwrap(), first);
    let correction = BottleContents::new(700, 1, BottleStatus::Opened).unwrap();
    let fixed = change_bottle(&pool, FIRST, 1, BottleChange::Correct(correction))
        .await
        .unwrap();
    assert_eq!(fixed.contents, correction);
    assert!(matches!(
        change_bottle(&pool, FIRST, 2, BottleChange::Pour(2)).await,
        Err(InventoryError::Contents(ContentsError::InvalidPour))
    ));
    let cleared = change_bottle(
        &pool,
        FIRST,
        2,
        BottleChange::Acquisition(Acquisition::default()),
    )
    .await
    .unwrap();
    assert_eq!(cleared.acquisition, Acquisition::default());
    assert_eq!(bottle(&pool, FIRST).await.unwrap(), cleared);
    assert_eq!(cleared.revision, 3);
    pool.close().await;
}

#[tokio::test]
async fn concurrent_pours_only_debit_once() {
    let (_dir, pool) = setup().await;
    change_bottle(&pool, FIRST, 1, BottleChange::Open)
        .await
        .unwrap();
    let pour = || change_bottle(&pool, FIRST, 2, BottleChange::Pour(500));
    let results = tokio::join!(pour(), pour());
    assert!(matches!(
        results,
        (Ok(_), Err(InventoryError::Conflict)) | (Err(InventoryError::Conflict), Ok(_))
    ));
    let current = bottle(&pool, FIRST).await.unwrap();
    assert_eq!(current.contents.remaining_ml(), 250);
    assert_eq!(current.revision, 3);
    pool.close().await;
}
