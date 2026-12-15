//! F08: tasting notes persist independently of physical bottle inventory.

use caskhead::{
    application::{
        BottleChange, InventoryError, add_tasting, bottle, bottle_metadata, bottle_revision,
        change_bottle, create_bottle, create_release, tasting,
    },
    domain::{
        Acquisition, Bottle, BottleContents, BottleId, BottleMetadata, BottleStatus, Rating,
        ReleaseDetails, ReleaseId, TastingDraft, TastingId,
    },
    storage,
};
use sqlx::SqlitePool;
use tempfile::{TempDir, tempdir};

const PRODUCT: ReleaseId = ReleaseId([1; 16]);
const FIRST: BottleId = BottleId([2; 16]);
const SECOND: BottleId = BottleId([3; 16]);
const UNRATED: TastingId = TastingId([4; 16]);
const ZERO: TastingId = TastingId([5; 16]);
const OTHER: TastingId = TastingId([6; 16]);

async fn setup() -> (TempDir, SqlitePool) {
    let dir = tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    create_release(
        &pool,
        PRODUCT,
        &ReleaseDetails {
            name: "Synthetic rye".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    (dir, pool)
}

async fn opened_bottle(pool: &SqlitePool, id: BottleId, remaining: u32) -> Bottle {
    create_bottle(
        pool,
        id,
        PRODUCT,
        BottleContents::new(700, remaining, BottleStatus::Opened).unwrap(),
        Acquisition {
            location: Some("Sample shelf".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

fn unrated_draft() -> TastingDraft {
    TastingDraft {
        date: "2024-02-29".into(),
        ..Default::default()
    }
}

fn zero_draft() -> TastingDraft {
    TastingDraft {
        rating: Some("0.0".parse().unwrap()),
        tags: vec![" Vanilla ".into(), "oak".into(), "OAK".into()],
        nose: Some("  Zeste de citron  ".into()),
        palate: Some("Honey & crème".into()),
        finish: Some("Dry".into()),
        notes: Some("Retaste\nwith water".into()),
        ..unrated_draft()
    }
}

#[tokio::test]
async fn same_day_notes_keep_their_physical_bottle_and_fields_after_restart() {
    let (live, pool) = setup().await;
    let first = opened_bottle(&pool, FIRST, 540).await;
    let second = opened_bottle(&pool, SECOND, 660).await;
    let labels = BottleMetadata::new(vec!["Gift".into()], vec![]).unwrap();
    let first = change_bottle(
        &pool,
        first.id,
        first.revision,
        BottleChange::Metadata(labels.clone()),
    )
    .await
    .unwrap();

    let other = TastingDraft {
        rating: Some("7.5".parse().unwrap()),
        tags: vec!["Spice".into()],
        ..unrated_draft()
    };
    for (id, bottle_id, draft) in [
        (UNRATED, FIRST, unrated_draft()),
        (ZERO, FIRST, zero_draft()),
        (OTHER, SECOND, other.clone()),
    ] {
        add_tasting(&pool, id, draft.for_bottle(bottle_id).unwrap())
            .await
            .unwrap();
    }
    pool.close().await;

    let pool = storage::open(live.path()).await.unwrap();
    let zero = tasting(&pool, ZERO).await.unwrap();
    assert_eq!(zero.bottle_id(), FIRST);
    assert_eq!(zero.details().rating.map(Rating::tenths), Some(0));
    assert_eq!(
        zero.details(),
        &TastingDraft {
            tags: vec!["oak".into(), "vanilla".into()],
            ..zero_draft()
        }
    );
    let unrated = tasting(&pool, UNRATED).await.unwrap();
    assert_eq!(unrated.bottle_id(), FIRST);
    assert_eq!(unrated.details(), &unrated_draft());
    let sibling = tasting(&pool, OTHER).await.unwrap();
    assert_eq!(sibling.bottle_id(), SECOND);
    assert_eq!(
        sibling.details(),
        &TastingDraft {
            tags: vec!["spice".into()],
            ..other
        }
    );
    assert_eq!(
        bottle_metadata(&pool, first.id, first.revision)
            .await
            .unwrap(),
        labels
    );
    for before in [first, second] {
        assert_eq!(bottle(&pool, before.id).await.unwrap(), before);
        assert!(matches!(
            bottle_revision(&pool, before.id, before.revision + 1).await,
            Err(InventoryError::Missing)
        ));
    }
    pool.close().await;
}

#[tokio::test]
async fn missing_duplicate_and_archived_inserts_do_not_change_the_journal() {
    let (_live, pool) = setup().await;
    let first = opened_bottle(&pool, FIRST, 540).await;
    let missing_bottle = BottleId([8; 16]);
    assert!(matches!(
        tasting(&pool, OTHER).await,
        Err(InventoryError::Missing)
    ));
    assert!(matches!(
        add_tasting(
            &pool,
            OTHER,
            unrated_draft().for_bottle(missing_bottle).unwrap()
        )
        .await,
        Err(InventoryError::Missing)
    ));
    assert!(matches!(
        tasting(&pool, OTHER).await,
        Err(InventoryError::Missing)
    ));

    let original = zero_draft().for_bottle(FIRST).unwrap();
    add_tasting(&pool, ZERO, original.clone()).await.unwrap();
    opened_bottle(&pool, SECOND, 660).await;
    assert!(matches!(
        add_tasting(&pool, ZERO, unrated_draft().for_bottle(SECOND).unwrap()).await,
        Err(InventoryError::Conflict)
    ));
    assert_eq!(tasting(&pool, ZERO).await.unwrap(), original);

    change_bottle(&pool, FIRST, first.revision, BottleChange::Archive)
        .await
        .unwrap();
    assert!(matches!(
        add_tasting(&pool, UNRATED, unrated_draft().for_bottle(FIRST).unwrap()).await,
        Err(InventoryError::Archived)
    ));
    assert!(matches!(
        tasting(&pool, UNRATED).await,
        Err(InventoryError::Missing)
    ));
    assert_eq!(tasting(&pool, ZERO).await.unwrap(), original);
    pool.close().await;
}

#[tokio::test]
async fn failed_flavor_tag_insert_does_not_leave_a_note() {
    let (_live, pool) = setup().await;
    opened_bottle(&pool, FIRST, 540).await;
    sqlx::query(
        "CREATE TRIGGER reject_tasting_tag BEFORE INSERT ON tasting_tag
         WHEN NEW.tag = 'vanilla' BEGIN SELECT RAISE(ABORT, 'test tag rejection'); END",
    )
    .execute(&pool)
    .await
    .unwrap();

    let note = zero_draft().for_bottle(FIRST).unwrap();
    assert!(matches!(
        add_tasting(&pool, ZERO, note.clone()).await,
        Err(InventoryError::Storage(_))
    ));
    assert!(matches!(
        tasting(&pool, ZERO).await,
        Err(InventoryError::Missing)
    ));
    let tags: i64 = sqlx::query_scalar("SELECT count(*) FROM tasting_tag")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(tags, 0);

    sqlx::query("DROP TRIGGER reject_tasting_tag")
        .execute(&pool)
        .await
        .unwrap();
    add_tasting(&pool, ZERO, note.clone()).await.unwrap();
    assert_eq!(tasting(&pool, ZERO).await.unwrap(), note);
    pool.close().await;
}

#[tokio::test]
async fn archived_bottles_notes_round_trip_through_backup_without_source() {
    let (live, pool) = setup().await;
    let first = opened_bottle(&pool, FIRST, 540).await;
    let unrated = unrated_draft().for_bottle(FIRST).unwrap();
    let zero = zero_draft().for_bottle(FIRST).unwrap();
    add_tasting(&pool, UNRATED, unrated.clone()).await.unwrap();
    add_tasting(&pool, ZERO, zero.clone()).await.unwrap();
    let archived = change_bottle(&pool, FIRST, first.revision, BottleChange::Archive)
        .await
        .unwrap();
    let parent = tempdir().unwrap();
    let zip = parent.path().join("tastings.zip");
    storage::backup_zip(&pool, &zip).await.unwrap();
    pool.close().await;
    live.close().unwrap();

    let scratch = storage::restore_scratch(&zip, parent.path()).await.unwrap();
    let copy = storage::open_current_read_only(scratch.path())
        .await
        .unwrap();
    assert_eq!(bottle(&copy, FIRST).await.unwrap(), archived);
    assert_eq!(tasting(&copy, UNRATED).await.unwrap(), unrated);
    assert_eq!(tasting(&copy, ZERO).await.unwrap(), zero);
    copy.close().await;
}
