//! Check the physical revision rows independently of application history reads.
use caskhead::domain::BottleId;
use sqlx::SqlitePool;

/// Only the second purchase changed. A rejected edit or replay must leave no extra rows.
pub(super) async fn check(pool: &SqlitePool, second: BottleId, current: i64) {
    for (query, expected) in [
        (
            "SELECT bottle_id, revision FROM bottle_history ORDER BY revision",
            (1..current).collect::<Vec<_>>(),
        ),
        ("SELECT bottle_id, revision FROM bottle_metadata", vec![2]),
        ("SELECT bottle_id, revision FROM photo", vec![3]),
    ] {
        let rows: Vec<(Vec<u8>, i64)> = sqlx::query_as(query).fetch_all(pool).await.unwrap();
        assert_eq!(
            rows,
            expected
                .into_iter()
                .map(|r| (second.0.to_vec(), r))
                .collect::<Vec<_>>()
        );
    }
}
