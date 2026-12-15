use crate::domain::BottleId;
use sqlx::{QueryBuilder, Sqlite, SqliteConnection};

/// Persist a new blind flight in draw order, with one-based slots and no ratings.
///
/// The caller must draw eligible bottles on this connection inside the same
/// `BEGIN IMMEDIATE` transaction. Invalid size or duplicate bottles are rejected
/// before writing. The caller must roll back on error, since a failed item insert
/// can leave the new header in the transaction. An existing ID is never replaced.
pub(crate) async fn insert(
    db: &mut SqliteConnection,
    id: [u8; 16],
    order: &[BottleId],
) -> sqlx::Result<()> {
    if !(2..=24).contains(&order.len()) {
        return Err(sqlx::Error::InvalidArgument(
            "flight must contain 2 to 24 bottles".into(),
        ));
    }
    if order
        .iter()
        .enumerate()
        .any(|(index, bottle)| order[..index].contains(bottle))
    {
        return Err(sqlx::Error::InvalidArgument(
            "flight bottles must be distinct".into(),
        ));
    }

    sqlx::query("INSERT INTO flight (id, slot_count) VALUES (?, ?)")
        .bind(id)
        .bind(order.len() as i64)
        .execute(&mut *db)
        .await?;

    let mut sql = QueryBuilder::<Sqlite>::new(
        "INSERT INTO flight_item (flight_id, slot, bottle_id, rating) ",
    );
    sql.push_values(order.iter().enumerate(), |mut row, (index, bottle)| {
        row.push_bind(id)
            .push_bind((index + 1) as i64)
            .push_bind(bottle.0)
            .push("NULL");
    });
    sql.build().execute(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::insert;
    use crate::domain::BottleId;
    use sqlx::{Connection, SqliteConnection};

    const FLIGHT: [u8; 16] = [42; 16];

    fn bottle(n: u8) -> BottleId {
        BottleId([n; 16])
    }

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        // Scratch schema for the insert contract; migration coverage lives separately.
        sqlx::raw_sql(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE bottle (id BLOB PRIMARY KEY CHECK(length(id) = 16)) STRICT;
             CREATE TABLE flight (
                 id BLOB PRIMARY KEY CHECK(length(id) = 16),
                 slot_count INTEGER NOT NULL CHECK(slot_count BETWEEN 2 AND 24),
                 revealed INTEGER NOT NULL DEFAULT 0 CHECK(revealed IN (0, 1)),
                 revision INTEGER NOT NULL DEFAULT 1,
                 created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             ) STRICT;
             CREATE TABLE flight_item (
                 flight_id BLOB NOT NULL REFERENCES flight(id),
                 slot INTEGER NOT NULL CHECK(slot BETWEEN 1 AND 24),
                 bottle_id BLOB NOT NULL REFERENCES bottle(id),
                 rating INTEGER CHECK(rating BETWEEN 0 AND 100),
                 PRIMARY KEY (flight_id, slot),
                 UNIQUE (flight_id, bottle_id)
             ) STRICT;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        for n in 1..=25 {
            sqlx::query("INSERT INTO bottle (id) VALUES (?)")
                .bind(bottle(n).0)
                .execute(&mut db)
                .await
                .unwrap();
        }
        db
    }

    async fn header(db: &mut SqliteConnection) -> (i64, i64, i64) {
        sqlx::query_as("SELECT slot_count, revealed, revision FROM flight WHERE id = ?")
            .bind(FLIGHT)
            .fetch_one(db)
            .await
            .unwrap()
    }

    async fn items(db: &mut SqliteConnection) -> Vec<(i64, [u8; 16], Option<i64>)> {
        sqlx::query_as(
            "SELECT slot, bottle_id, rating FROM flight_item WHERE flight_id = ? ORDER BY slot",
        )
        .bind(FLIGHT)
        .fetch_all(db)
        .await
        .unwrap()
    }

    async fn assert_empty(db: &mut SqliteConnection) {
        let counts: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM flight), (SELECT count(*) FROM flight_item)",
        )
        .fetch_one(db)
        .await
        .unwrap();
        assert_eq!(counts, (0, 0));
    }

    #[tokio::test]
    async fn preserves_draw_order_in_one_based_unscored_slots() {
        let mut db = database().await;
        let order: Vec<_> = (1..=24).rev().map(bottle).collect();
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        insert(&mut tx, FLIGHT, &order).await.unwrap();
        tx.commit().await.unwrap();

        assert_eq!(header(&mut db).await, (24, 0, 1));
        let expected: Vec<_> = (1..=24)
            .zip(order)
            .map(|(slot, id)| (slot, id.0, None))
            .collect();
        assert_eq!(items(&mut db).await, expected);
    }

    #[tokio::test]
    async fn rejects_invalid_counts_before_writing() {
        let mut db = database().await;
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        for count in [0, 1, 25] {
            let order: Vec<_> = (1..=count).map(bottle).collect();
            assert!(matches!(
                insert(&mut tx, FLIGHT, &order).await,
                Err(sqlx::Error::InvalidArgument(_))
            ));
            assert_empty(&mut tx).await;
        }
        tx.rollback().await.unwrap();
    }

    #[tokio::test]
    async fn rejects_duplicate_bottles_before_writing() {
        let mut db = database().await;
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let order = [bottle(1), bottle(2), bottle(1)];
        assert!(matches!(
            insert(&mut tx, FLIGHT, &order).await,
            Err(sqlx::Error::InvalidArgument(_))
        ));
        assert_empty(&mut tx).await;
        tx.rollback().await.unwrap();
    }

    #[tokio::test]
    async fn reused_flight_id_does_not_overwrite_header_or_items() {
        let mut db = database().await;
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        insert(&mut tx, FLIGHT, &[bottle(2), bottle(1)])
            .await
            .unwrap();
        sqlx::query("UPDATE flight_item SET rating = 0 WHERE flight_id = ? AND slot = 1")
            .bind(FLIGHT)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();

        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let error = insert(&mut tx, FLIGHT, &[bottle(3), bottle(4), bottle(5)])
            .await
            .unwrap_err();
        assert!(error.as_database_error().unwrap().is_unique_violation());
        assert_eq!(header(&mut tx).await, (2, 0, 1));
        assert_eq!(
            items(&mut tx).await,
            [(1, bottle(2).0, Some(0)), (2, bottle(1).0, None)]
        );
        tx.rollback().await.unwrap();
    }

    #[tokio::test]
    async fn caller_can_roll_back_and_retry_after_missing_bottle() {
        let mut db = database().await;
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let error = insert(&mut tx, FLIGHT, &[bottle(1), bottle(99)])
            .await
            .unwrap_err();
        assert!(
            error
                .as_database_error()
                .unwrap()
                .is_foreign_key_violation()
        );
        tx.rollback().await.unwrap();
        assert_empty(&mut db).await;

        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        insert(&mut tx, FLIGHT, &[bottle(1), bottle(2)])
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(header(&mut db).await, (2, 0, 1));
        assert_eq!(
            items(&mut db).await,
            [(1, bottle(1).0, None), (2, bottle(2).0, None)]
        );
    }
}
