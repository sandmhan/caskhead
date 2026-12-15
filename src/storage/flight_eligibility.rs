use crate::domain::{BottleId, BottleStatus, CollectionQuery};
use sqlx::{QueryBuilder, Row, Sqlite, SqliteConnection};

const MAX_CANDIDATES: u16 = 10_000;

/// Read all matching opened, nonarchived bottles with liquid, including bottles
/// on retired releases. Use validated collection filters; ignore their archive,
/// status, and pagination settings. Return `None` if over 10,000 bottles match,
/// never a truncated pool. An empty pool is `Some(vec![])`.
pub(crate) async fn candidates(
    db: &mut SqliteConnection,
    filters: &CollectionQuery,
) -> sqlx::Result<Option<Vec<BottleId>>> {
    let query = CollectionQuery {
        include_archived: false,
        status: Some(BottleStatus::Opened),
        ..filters.clone()
    };
    // Join only the bottle's single release. The shared tag predicate uses EXISTS.
    let mut sql = QueryBuilder::<Sqlite>::new(
        "SELECT b.id FROM bottle b JOIN release r
         ON r.id = b.release_id AND b.remaining_ml > 0",
    );
    super::bottles::filter_and_order(&mut sql, &query);
    sql.push(" LIMIT ").push_bind(i64::from(MAX_CANDIDATES) + 1);
    let rows = sql.build().fetch_all(db).await?;
    if rows.len() > usize::from(MAX_CANDIDATES) {
        return Ok(None);
    }
    rows.into_iter()
        .map(|row| row.try_get::<[u8; 16], _>("id").map(BottleId))
        .collect::<sqlx::Result<_>>()
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::candidates;
    use crate::domain::{BottleId, BottleStatus, CollectionQuery, CollectionSort};
    use crate::storage::MIGRATIONS;
    use sqlx::{Connection, SqliteConnection};

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for &migration in MIGRATIONS {
            sqlx::raw_sql(migration).execute(&mut db).await.unwrap();
        }
        db
    }

    const FILTER_FIXTURE: &str = "
        WITH releases(n, name, brand, kind, retired) AS (VALUES
            (1, 'Cask 100%_ Rye', NULL, 'Rye', '2024-01-01'),
            (2, 'House Rye', 'Brand 100%_', 'Rye', NULL),
            (3, 'Cask 100XY Rye', NULL, 'Rye', NULL),
            (4, 'Cask 100%_ Malt', NULL, 'Malt', NULL))
        INSERT INTO release (id, name, brand, type, archive_at)
        SELECT unhex(printf('%032x', n)), name, brand, kind, retired FROM releases;

        WITH purchases(n, release, ml, state, shelf) AS (VALUES
            (1, 1, 1, 'opened', 'Shelf A'),
            (2, 1, 1, 'opened', 'shelf a'),
            (3, 2, 2, 'opened', 'SHELF A'),
            (4, 3, 30, 'opened', 'Shelf A'),
            (5, 4, 40, 'opened', 'Shelf A'),
            (6, 1, 50, 'opened', 'Shelf B'),
            (7, 1, 60, 'opened', 'Shelf A'),
            (8, 1, 700, 'sealed', 'Shelf A'),
            (9, 1, 0, 'finished', 'Shelf A'),
            (10, 1, 600, 'opened', 'Shelf A'))
        INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location)
        SELECT unhex(printf('%032x', n)), unhex(printf('%032x', release)), 700, ml, state, shelf
        FROM purchases;

        INSERT INTO bottle_metadata (bottle_id, revision) SELECT id, revision FROM bottle;
        INSERT INTO bottle_tag (bottle_id, revision, tag) SELECT id, revision, 'oak' FROM bottle;
        INSERT INTO bottle_tag (bottle_id, revision, tag)
        VALUES (unhex(printf('%032x', 1)), 1, 'smoke');
        UPDATE bottle SET revision = 2 WHERE id = unhex(printf('%032x', 7));
        INSERT INTO bottle_metadata (bottle_id, revision) VALUES (unhex(printf('%032x', 7)), 2);
        UPDATE bottle SET archive_at = '2024-02-01', revision = 2
        WHERE id = unhex(printf('%032x', 10));";

    // Simulate damaged contents to exercise the positive-volume predicate
    // independently of the normal schema's opened-bottle constraint.
    const NONPOSITIVE_FIXTURE: &str = "
        PRAGMA ignore_check_constraints = ON;
        INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status) VALUES
            (unhex(printf('%032x', 11)), unhex(printf('%032x', 1)), 700, 0, 'opened'),
            (unhex(printf('%032x', 12)), unhex(printf('%032x', 1)), 700, -1, 'opened');
        PRAGMA ignore_check_constraints = OFF;";

    fn id(n: u128) -> BottleId {
        BottleId(n.to_be_bytes())
    }

    #[tokio::test]
    async fn reads_only_open_nonarchived_bottles_with_liquid_across_all_pages() {
        let mut db = database().await;
        sqlx::raw_sql(FILTER_FIXTURE)
            .execute(&mut db)
            .await
            .unwrap();
        sqlx::raw_sql(NONPOSITIVE_FIXTURE)
            .execute(&mut db)
            .await
            .unwrap();
        let query = CollectionQuery {
            status: Some(BottleStatus::Finished),
            include_archived: true,
            sort: CollectionSort::RemainingLeast,
            page: 99,
            page_size: 1,
            ..CollectionQuery::default()
        };
        query.validate().unwrap();
        assert_eq!(
            candidates(&mut db, &query).await.unwrap(),
            Some((1..=7).map(id).collect())
        );
    }

    #[tokio::test]
    async fn combines_literal_and_current_metadata_filters_without_merging_purchases() {
        let mut db = database().await;
        sqlx::raw_sql(FILTER_FIXTURE)
            .execute(&mut db)
            .await
            .unwrap();
        let query = CollectionQuery {
            search: "100%_".into(),
            kind: Some("rye".into()),
            location: Some("shelf a".into()),
            tag: Some(" OAK ".into()),
            sort: CollectionSort::RemainingLeast,
            ..CollectionQuery::default()
        };
        query.validate().unwrap();
        assert_eq!(
            candidates(&mut db, &query).await.unwrap(),
            Some(vec![id(1), id(2), id(3)])
        );
    }

    const LIMIT_FIXTURE: &str = "
        INSERT INTO release (id, name) VALUES (zeroblob(16), 'Fixture');
        WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM ids WHERE n < 10001)
        INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
        SELECT unhex(printf('%032x', n)), zeroblob(16), 700, 700,
               CASE WHEN n = 10001 THEN 'sealed' ELSE 'opened' END FROM ids;";

    #[tokio::test]
    async fn accepts_ten_thousand_matches_and_rejects_the_next() {
        let mut db = database().await;
        sqlx::raw_sql(LIMIT_FIXTURE).execute(&mut db).await.unwrap();
        let query = CollectionQuery::default();
        assert_eq!(
            candidates(&mut db, &query).await.unwrap(),
            Some((1..=10_000).map(id).collect())
        );
        sqlx::query("UPDATE bottle SET status = 'opened', revision = 2 WHERE id = ?")
            .bind(id(10_001).0)
            .execute(&mut db)
            .await
            .unwrap();
        assert_eq!(candidates(&mut db, &query).await.unwrap(), None);
    }

    #[tokio::test]
    async fn rejects_non_uuid_length_bottle_ids() {
        for length in [15_i64, 17] {
            let mut db = database().await;
            sqlx::raw_sql(
                "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Fixture');
                 PRAGMA ignore_check_constraints = ON;",
            )
            .execute(&mut db)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
                 VALUES (zeroblob(?), zeroblob(16), 700, 700, 'opened')",
            )
            .bind(length)
            .execute(&mut db)
            .await
            .unwrap();
            assert!(matches!(
                candidates(&mut db, &CollectionQuery::default()).await,
                Err(sqlx::Error::ColumnDecode { .. })
            ));
        }
    }
}
