//! F11/F16: saved assignments and scores are private, atomic and recoverable.
use caskhead::{
    application::flights::{FlightError, create_flight, load_flight, reveal_flight, score_flight},
    domain::{CollectionQuery, FlightId, Rating},
    storage,
};
use sqlx::SqlitePool;
use tempfile::tempdir;

const ID: FlightId = FlightId([77; 16]);

async fn seed(pool: &SqlitePool) {
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES (zeroblob(16),'Private rye');
         WITH purchases(n, location) AS (VALUES (1,'North'),(2,'North'),(3,'South'))
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location)
            SELECT unhex(printf('%032x',n)),zeroblob(16),700,n,'opened',location FROM purchases;",
    )
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn saved_draw_keeps_private_order_and_zero_after_restart_archive_and_restore() {
    let root = tempdir().unwrap();
    let live = root.path().join("live");
    let pool = storage::open(&live).await.unwrap();
    seed(&pool).await;
    let filters = CollectionQuery {
        location: Some("North".into()),
        ..Default::default()
    };
    assert!(matches!(
        create_flight(&pool, ID, &filters, 3).await,
        Err(FlightError::NotEnough)
    ));
    assert!(matches!(
        load_flight(&pool, ID).await,
        Err(FlightError::Missing)
    ));
    let flight = create_flight(&pool, ID, &filters, 2).await.unwrap();
    let order = flight.assignments().to_vec();
    let mut ids: Vec<_> = order.iter().map(|id| u128::from_be_bytes(id.0)).collect();
    ids.sort_unstable();
    assert_eq!(ids, [1, 2]);
    assert_eq!(flight.revision(), 1);
    assert!(!flight.revealed());
    assert!(matches!(
        create_flight(&pool, ID, &filters, 2).await,
        Err(FlightError::Conflict)
    ));
    let zero = Rating::from_tenths(0).unwrap();
    score_flight(&pool, ID, 1, 1, Some(zero)).await.unwrap();
    sqlx::query("UPDATE bottle SET archive_at=CURRENT_TIMESTAMP,revision=revision+1")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;

    let pool = storage::open(&live).await.unwrap();
    let saved = load_flight(&pool, ID).await.unwrap();
    assert_eq!(saved.assignments(), order);
    assert_eq!(saved.revision(), 2);
    assert!(!saved.revealed());
    assert_eq!(
        serde_json::to_string(saved.blind_sheet()).unwrap(),
        r#"[{"slot":1,"rating_tenths":0},{"slot":2,"rating_tenths":null}]"#
    );
    assert!(matches!(
        reveal_flight(&pool, ID, 1).await,
        Err(FlightError::Conflict)
    ));
    reveal_flight(&pool, ID, 2).await.unwrap();
    assert!(matches!(
        score_flight(&pool, ID, 3, 1, None).await,
        Err(FlightError::Conflict)
    ));
    assert!(matches!(
        reveal_flight(&pool, ID, 3).await,
        Err(FlightError::Conflict)
    ));
    let archive = root.path().join("flight.zip");
    storage::backup_zip(&pool, &archive).await.unwrap();
    pool.close().await;
    let copy = storage::restore_scratch(&archive, root.path())
        .await
        .unwrap();
    let restored = storage::open_current_read_only(copy.path()).await.unwrap();
    let saved = load_flight(&restored, ID).await.unwrap();
    assert!(saved.revealed());
    assert_eq!(saved.revision(), 3);
    assert_eq!(saved.assignments(), order);
    assert_eq!(saved.blind_sheet().scores(), &[Some(zero), None]);
    restored.close().await;
}

#[tokio::test]
async fn exactly_one_concurrent_score_commits_and_a_score_can_be_cleared() {
    let dir = tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    seed(&pool).await;
    create_flight(&pool, ID, &CollectionQuery::default(), 2)
        .await
        .unwrap();
    let value = Rating::from_tenths(100).unwrap();
    let (a, b) = tokio::join!(
        score_flight(&pool, ID, 1, 1, Some(value)),
        score_flight(&pool, ID, 1, 2, Some(value))
    );
    let slot = match (a, b) {
        (Ok(_), Err(FlightError::Conflict)) => 1,
        (Err(FlightError::Conflict), Ok(_)) => 2,
        _ => panic!("expected exactly one committed score"),
    };
    let saved = load_flight(&pool, ID).await.unwrap();
    assert_eq!(saved.revision(), 2);
    assert_eq!(saved.blind_sheet().scores()[slot - 1], Some(value));
    assert_eq!(saved.blind_sheet().scores()[2 - slot], None);
    score_flight(&pool, ID, 2, slot, None).await.unwrap();
    let saved = load_flight(&pool, ID).await.unwrap();
    assert_eq!(saved.revision(), 3);
    assert_eq!(saved.blind_sheet().scores(), &[None, None]);
    pool.close().await;
}

#[tokio::test]
async fn failed_item_writes_leave_no_header_or_revision_change() {
    let dir = tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    seed(&pool).await;
    sqlx::raw_sql(
        "CREATE TRIGGER fail_item BEFORE INSERT ON flight_item WHEN NEW.slot = 2
        BEGIN SELECT RAISE(ABORT, 'private slot'); END;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let filters = CollectionQuery::default();
    assert!(matches!(
        create_flight(&pool, ID, &filters, 2).await,
        Err(FlightError::Storage)
    ));
    assert!(matches!(
        load_flight(&pool, ID).await,
        Err(FlightError::Missing)
    ));
    sqlx::raw_sql(
        "DROP TRIGGER fail_item; CREATE TRIGGER fail_score BEFORE UPDATE ON flight_item
        BEGIN SELECT RAISE(ABORT, 'private score'); END;",
    )
    .execute(&pool)
    .await
    .unwrap();
    create_flight(&pool, ID, &filters, 2).await.unwrap();
    let score = Rating::from_tenths(50).unwrap();
    for slot in [0, 3, usize::MAX] {
        assert!(matches!(
            score_flight(&pool, ID, 1, slot, Some(score)).await,
            Err(FlightError::InvalidSlot)
        ));
    }
    assert!(matches!(
        score_flight(&pool, ID, 1, 1, Some(score)).await,
        Err(FlightError::Storage)
    ));
    let saved = load_flight(&pool, ID).await.unwrap();
    assert_eq!(saved.revision(), 1);
    assert_eq!(saved.blind_sheet().scores(), &[None, None]);
    pool.close().await;
}
