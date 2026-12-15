//! F11 (partial): the private draw and anonymous sheet share only the slot order.
use caskhead::{
    application::flights::{FlightError, draw_flight},
    domain::{BottleId, BottleStatus, CollectionQuery, Rating},
    storage,
};
use serde_json::json;

const FIXTURE: &str = "
    INSERT INTO release (id, name, type, archive_at) VALUES
      (zeroblob(16), 'Private label 100%_', 'Rye', '2024-01-01'),
      (unhex(printf('%032x', 1)), 'Private label 100XY', 'Rye', NULL);
    WITH purchases(n, release, ml, status, archived) AS (VALUES
      (1, 0, 1, 'opened', NULL), (2, 0, 40, 'opened', NULL),
      (3, 0, 700, 'sealed', NULL), (4, 0, 0, 'finished', NULL),
      (5, 0, 40, 'opened', '2024-01-01'), (6, 1, 40, 'opened', NULL))
    INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, archive_at)
    SELECT unhex(printf('%032x', n)), unhex(printf('%032x', release)), 700, ml, status, archived
    FROM purchases;";

#[tokio::test]
async fn private_draw_reads_all_matches_and_projects_only_anonymous_slots() {
    let dir = tempfile::tempdir().unwrap();
    let writer = storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(FIXTURE).execute(&writer).await.unwrap();
    writer.close().await;
    let reader = storage::open_current_read_only(dir.path()).await.unwrap();
    let query = CollectionQuery {
        search: "100%_".into(),
        kind: Some("rye".into()),
        status: Some(BottleStatus::Sealed),
        include_archived: true,
        page: 0,
        page_size: 1,
        ..Default::default()
    };
    let flight = draw_flight(&reader, &query, 2).await.unwrap();
    let mut ids = flight.assignments().to_vec();
    ids.sort_unstable_by_key(|id| id.0);
    assert_eq!(ids, [1_u128, 2].map(|n| BottleId(n.to_be_bytes())));
    assert_eq!(
        serde_json::to_value(flight.blind_sheet()).unwrap(),
        json!([
            {"slot": 1, "rating_tenths": null},
            {"slot": 2, "rating_tenths": null}
        ])
    );
    let mut scores = flight.blind_sheet().clone();
    assert!(scores.set_score(1, Some(Rating::from_tenths(0).unwrap())));
    assert_eq!(
        serde_json::to_value(scores).unwrap(),
        json!([
            {"slot": 1, "rating_tenths": 0},
            {"slot": 2, "rating_tenths": null}
        ])
    );
    reader.close().await;
}

#[tokio::test]
async fn invalid_input_fails_before_storage_and_insufficient_pool_yields_no_flight() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    assert!(matches!(
        draw_flight(&pool, &CollectionQuery::default(), 2).await,
        Err(FlightError::NotEnough)
    ));
    pool.close().await;
    assert!(matches!(
        draw_flight(&pool, &CollectionQuery::default(), 25).await,
        Err(FlightError::InvalidCount)
    ));
    let query = CollectionQuery {
        search: "label\0private".into(),
        ..Default::default()
    };
    assert!(matches!(
        draw_flight(&pool, &query, 2).await,
        Err(FlightError::InvalidFilter("search"))
    ));
}
