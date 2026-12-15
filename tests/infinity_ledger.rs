//! #13 (F12): owner-authorized library transfers and exact replay.

use caskhead::{
    application::{
        InventoryError, ReleaseChange, bottle, bottle_revision, change_release,
        create_release_with_bottle,
        infinity::{Change, Error, change, create, load},
    },
    domain::{
        Acquisition, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId,
        infinity::{InfinityError, InfinityId, Ratio},
    },
    storage,
};
use sqlx::SqlitePool;
use tempfile::tempdir;

const BLEND: InfinityId = InfinityId([1; 16]);
const A: BottleId = BottleId([2; 16]);
const B: BottleId = BottleId([3; 16]);

async fn source(pool: &SqlitePool, id: BottleId, name: &str, abv_bp: Option<u16>) {
    create_release_with_bottle(
        pool,
        ReleaseId(id.0),
        &ReleaseDetails {
            name: name.into(),
            abv_bp,
            ..Default::default()
        },
        id,
        BottleContents::new(200, 100, BottleStatus::Opened).unwrap(),
        Acquisition::default(),
    )
    .await
    .unwrap();
}

fn add(source: BottleId, volume_ml: u32) -> Change {
    Change::Add {
        source,
        bottle_revision: 1,
        release_revision: 1,
        volume_ml,
    }
}

fn ratio(value: &Ratio) -> (String, String) {
    (value.numerator_decimal(), value.denominator_decimal())
}

#[tokio::test]
async fn transfer_and_withdraw_replay_exact_snapshots_after_restart() {
    let dir = tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    source(&pool, A, "Original rye", Some(4000)).await;
    source(&pool, B, "Original malt", Some(6000)).await;
    let empty = create(&pool, BLEND, "House blend", 200).await.unwrap();
    assert_eq!(empty.revision, 1);
    assert!(empty.blend.abv_bp().is_none());
    assert!(matches!(
        create(&pool, BLEND, "Not a replacement", 200).await,
        Err(Error::Inventory(InventoryError::Conflict))
    ));
    change(&pool, BLEND, 1, add(A, 100)).await.unwrap();
    change(&pool, BLEND, 2, add(B, 100)).await.unwrap();
    change(&pool, BLEND, 3, Change::Withdraw { volume_ml: 50 })
        .await
        .unwrap();
    for id in [A, B] {
        let consumed = bottle(&pool, id).await.unwrap();
        assert_eq!(consumed.revision, 2);
        assert_eq!(consumed.contents.status(), BottleStatus::Finished);
        assert_eq!(consumed.contents.remaining_ml(), 0);
        let prior = bottle_revision(&pool, id, 1).await.unwrap();
        assert_eq!(prior.contents.remaining_ml(), 100);
    }
    change_release(
        &pool,
        ReleaseId(A.0),
        1,
        ReleaseChange::Edit(&ReleaseDetails {
            name: "Changed label".into(),
            abv_bp: Some(500),
            ..Default::default()
        }),
    )
    .await
    .unwrap();
    pool.close().await;

    let pool = storage::open(dir.path()).await.unwrap();
    let saved = load(&pool, BLEND).await.unwrap();
    assert_eq!(saved.name, "House blend");
    assert_eq!(saved.revision, 4);
    assert_eq!(saved.blend.remaining_ml(), 150);
    assert_eq!(
        ratio(saved.blend.abv_bp().unwrap()),
        ("5000".into(), "1".into())
    );
    let mut parts = saved.blend.composition();
    for (id, label, strength) in [(A, "Original rye", 4000), (B, "Original malt", 6000)] {
        let part = parts.next().unwrap();
        assert_eq!(part.source().bottle, id);
        assert_eq!(part.source().name, label);
        assert_eq!(part.abv_bp(), strength);
        assert_eq!(ratio(part.remaining_ml()), ("75".into(), "1".into()));
    }
    assert!(parts.next().is_none());
    pool.close().await;
}

#[tokio::test]
async fn zero_strength_replays_from_backup_and_is_distinct_from_a_drained_blend() {
    use caskhead::application::{BottleChange, change_bottle};
    let root = tempdir().unwrap();
    let pool = storage::open(&root.path().join("live")).await.unwrap();
    source(&pool, A, "Known zero", Some(0)).await;
    source(&pool, B, "Archived", Some(6000)).await;
    for (name, capacity) in [("\u{2003}", 1), ("N\0", 1), ("House", 0)] {
        assert!(create(&pool, BLEND, name, capacity).await.is_err());
    }
    create(&pool, BLEND, "Private", 200).await.unwrap();
    for amount in [0, 101] {
        assert!(change(&pool, BLEND, 1, add(A, amount)).await.is_err());
    }
    let archived = change_bottle(&pool, B, 1, BottleChange::Archive)
        .await
        .unwrap();
    let hidden = Change::Add {
        source: B,
        bottle_revision: archived.revision,
        release_revision: 1,
        volume_ml: 10,
    };
    assert!(matches!(
        change(&pool, BLEND, 1, hidden).await,
        Err(Error::Inventory(InventoryError::Archived))
    ));
    change(&pool, BLEND, 1, add(A, 10)).await.unwrap();
    assert!(matches!(
        change(&pool, BLEND, 1, Change::Withdraw { volume_ml: 1 }).await,
        Err(Error::Inventory(InventoryError::Conflict))
    ));
    let zip = root.path().join("private.zip");
    storage::backup_zip(&pool, &zip).await.unwrap();
    change(&pool, BLEND, 2, Change::Withdraw { volume_ml: 10 })
        .await
        .unwrap();
    assert!(load(&pool, BLEND).await.unwrap().blend.abv_bp().is_none());
    pool.close().await;
    let copy = storage::restore_scratch(&zip, root.path()).await.unwrap();
    let restored = storage::open_current_read_only(copy.path()).await.unwrap();
    let saved = load(&restored, BLEND).await.unwrap();
    assert_eq!(saved.revision, 2);
    assert_eq!(saved.blend.remaining_ml(), 10);
    assert_eq!(
        ratio(saved.blend.abv_bp().unwrap()),
        ("0".into(), "1".into())
    );
    assert_eq!(
        saved.blend.composition().next().unwrap().source().name,
        "Known zero"
    );
    assert_eq!(
        bottle(&restored, A).await.unwrap().contents.remaining_ml(),
        90
    );
    assert_eq!(
        bottle_revision(&restored, A, 1)
            .await
            .unwrap()
            .contents
            .remaining_ml(),
        100
    );
}

#[tokio::test]
async fn rejected_or_competing_transfers_leave_one_debit_and_one_entry() {
    let dir = tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    source(&pool, A, "First", Some(4000)).await;
    source(&pool, B, "Second", None).await;
    let other = InfinityId([4; 16]);
    let before = bottle(&pool, A).await.unwrap();
    create(&pool, BLEND, "Test blend", 100).await.unwrap();
    create(&pool, other, "Small blend", 20).await.unwrap();
    assert!(matches!(
        change(&pool, other, 1, add(A, 30)).await,
        Err(Error::Blend(InfinityError::CapacityExceeded))
    ));
    assert!(matches!(
        change(&pool, other, 1, Change::Withdraw { volume_ml: 1 }).await,
        Err(Error::Blend(InfinityError::Overdraw))
    ));
    assert_eq!(load(&pool, other).await.unwrap().revision, 1);

    // Fail after the source UPDATE and its history trigger, not before them.
    sqlx::raw_sql(
        "CREATE TRIGGER reject_entry BEFORE INSERT ON infinity_entry
        BEGIN SELECT RAISE(ABORT, 'synthetic entry failure'); END;",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        change(&pool, BLEND, 1, add(A, 30)).await,
        Err(Error::Inventory(InventoryError::Storage(_)))
    ));
    sqlx::query("DROP TRIGGER reject_entry")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(load(&pool, BLEND).await.unwrap().revision, 1);
    assert_eq!(bottle(&pool, A).await.unwrap(), before);
    let history: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(history, 0);

    let (first, second) = tokio::join!(
        change(&pool, BLEND, 1, add(A, 30)),
        change(&pool, BLEND, 1, add(A, 30)),
    );
    assert!(matches!(
        (first, second),
        (Ok(_), Err(Error::Inventory(InventoryError::Conflict)))
            | (Err(Error::Inventory(InventoryError::Conflict)), Ok(_))
    ));
    // A different container at its current revision still rejects stale source data.
    assert!(matches!(
        change(&pool, other, 1, add(A, 10)).await,
        Err(Error::Inventory(InventoryError::Conflict))
    ));
    assert!(matches!(
        change(&pool, other, 1, add(B, 10)).await,
        Err(Error::Inventory(InventoryError::Invalid("source ABV")))
    ));
    change_release(&pool, ReleaseId(B.0), 1, ReleaseChange::Archive)
        .await
        .unwrap();
    assert!(matches!(
        change(&pool, other, 1, add(B, 10)).await,
        Err(Error::Inventory(InventoryError::Conflict))
    ));
    let current = load(&pool, BLEND).await.unwrap();
    assert_eq!(current.revision, 2);
    assert_eq!(current.blend.remaining_ml(), 30);
    assert_eq!(current.blend.composition().len(), 1);
    assert_eq!(bottle(&pool, A).await.unwrap().contents.remaining_ml(), 70);
    assert_eq!(bottle(&pool, B).await.unwrap().contents.remaining_ml(), 100);
    assert_eq!(load(&pool, other).await.unwrap().revision, 1);
    pool.close().await;
}
