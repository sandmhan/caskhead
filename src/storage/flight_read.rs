//! Private storage read for a blind flight.

use crate::domain::{BottleId, Rating};
use sqlx::SqliteConnection;

const MAX_SLOTS: i64 = 24;

// Keep the header even if its slots are missing. Project malformed values to
// invalid sentinels so large corrupt values never reach SQLx, and so a corrupt
// rating is distinguishable from NULL (unrated).
const SELECT: &str = "
    SELECT CASE WHEN typeof(f.slot_count) = 'integer' THEN f.slot_count ELSE 0 END,
           CASE WHEN typeof(f.revision) = 'integer' THEN f.revision ELSE 0 END,
           CASE WHEN typeof(f.revealed) = 'integer' THEN f.revealed ELSE -1 END,
           CASE WHEN typeof(i.slot) = 'integer' THEN i.slot ELSE 0 END,
           CASE WHEN typeof(i.bottle_id) = 'blob' AND length(i.bottle_id) = 16
                THEN i.bottle_id END,
           CASE typeof(i.rating) WHEN 'integer' THEN i.rating WHEN 'null' THEN NULL ELSE -1 END
    FROM flight AS f
    LEFT JOIN flight_item AS i ON i.flight_id = f.id
    WHERE f.id = ?
    ORDER BY i.slot
    LIMIT ?";

type StoredRow = (i64, i64, i64, i64, Option<[u8; 16]>, Option<i64>);

/// Host-only snapshot, including bottle identities even before reveal.
/// Never use this as a participant response.
pub(crate) struct StoredFlight {
    pub(crate) revision: i64,
    pub(crate) revealed: bool,
    /// Items in one-based slot order; index zero is slot one.
    pub(crate) items: Vec<(BottleId, Option<Rating>)>,
}

/// Read a flight in one SQLite statement. Only an absent header returns `None`;
/// a present flight with malformed or incomplete slots returns an error.
pub(crate) async fn read(
    db: &mut SqliteConnection,
    id: [u8; 16],
) -> sqlx::Result<Option<StoredFlight>> {
    let rows = sqlx::query_as::<_, StoredRow>(SELECT)
        .bind(id)
        // Read one extra row to detect overflow instead of truncating it.
        .bind(MAX_SLOTS + 1)
        .fetch_all(db)
        .await
        .map_err(|_| sqlx::Error::Protocol("could not read stored flight".into()))?;
    let Some(&(slot_count, revision, revealed, ..)) = rows.first() else {
        return Ok(None);
    };
    if !(2..=MAX_SLOTS).contains(&slot_count) || rows.len() != slot_count as usize || revision < 1 {
        return Err(invalid_stored_flight());
    }
    let revealed = match revealed {
        0 => false,
        1 => true,
        _ => return Err(invalid_stored_flight()),
    };

    let mut items = Vec::with_capacity(rows.len());
    for (index, (_, _, _, slot, bottle_id, rating)) in rows.into_iter().enumerate() {
        let bottle = BottleId(bottle_id.ok_or_else(invalid_stored_flight)?);
        if slot != (index + 1) as i64 || items.iter().any(|(prior, _)| *prior == bottle) {
            return Err(invalid_stored_flight());
        }
        let rating = rating
            .map(Rating::from_tenths)
            .transpose()
            .map_err(|_| invalid_stored_flight())?;
        items.push((bottle, rating));
    }
    Ok(Some(StoredFlight {
        revision,
        revealed,
        items,
    }))
}

fn invalid_stored_flight() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored flight".into())
}

#[cfg(test)]
mod tests {
    use super::read;
    use crate::domain::{BottleId, Rating};
    use sqlx::{Connection, SqliteConnection};

    const FLIGHT: [u8; 16] = [1; 16];
    const FIXTURE: &str = "
        INSERT INTO flight (id, slot_count) VALUES (x'01010101010101010101010101010101', 3);
        INSERT INTO flight_item (flight_id, slot, bottle_id, rating) VALUES
            (x'01010101010101010101010101010101', 3, x'04040404040404040404040404040404', 100),
            (x'01010101010101010101010101010101', 1, x'03030303030303030303030303030303', NULL),
            (x'01010101010101010101010101010101', 2, x'02020202020202020202020202020202', 0);";

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        // Permit corrupt data (including storage classes and duplicate slots)
        // that the production constraints would normally reject.
        sqlx::raw_sql(
            "CREATE TABLE flight (
                id BLOB PRIMARY KEY, slot_count ANY,
                revealed ANY DEFAULT 0, revision ANY DEFAULT 1,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             ) STRICT;
             CREATE TABLE flight_item (
                flight_id BLOB NOT NULL REFERENCES flight(id), slot ANY,
                bottle_id ANY, rating ANY
             ) STRICT;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        db
    }

    #[tokio::test]
    async fn missing_flight_is_distinct_from_flight_without_items() {
        let mut db = database().await;
        assert!(read(&mut db, FLIGHT).await.unwrap().is_none());
        sqlx::query("INSERT INTO flight (id, slot_count) VALUES (?, 2)")
            .bind(FLIGHT)
            .execute(&mut db)
            .await
            .unwrap();
        assert_corrupt(&mut db).await;
        assert!(read(&mut db, [2; 16]).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn round_trips_slot_order_rating_extremes_and_reveal_state() {
        let mut db = database().await;
        sqlx::raw_sql(FIXTURE).execute(&mut db).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO flight (id, slot_count) VALUES (zeroblob(16), 2);
             INSERT INTO flight_item VALUES (zeroblob(16), 1, zeroblob(16), 51),
                                            (zeroblob(16), 2, x'01010101010101010101010101010101', NULL);",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let blind = read(&mut db, FLIGHT).await.unwrap().unwrap();
        assert_eq!(blind.revision, 1);
        assert!(!blind.revealed);
        assert_eq!(
            blind.items,
            [
                (BottleId([3; 16]), None),
                (BottleId([2; 16]), Some(Rating::from_tenths(0).unwrap())),
                (BottleId([4; 16]), Some(Rating::from_tenths(100).unwrap())),
            ]
        );

        sqlx::raw_sql(
            "UPDATE flight SET slot_count = 2, revealed = 1, revision = 7 WHERE id != zeroblob(16);
             DELETE FROM flight_item WHERE slot = 3;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let revealed = read(&mut db, FLIGHT).await.unwrap().unwrap();
        assert_eq!(revealed.revision, 7);
        assert!(revealed.revealed);
        assert_eq!(revealed.items, blind.items[..2]);
    }

    #[tokio::test]
    async fn rejects_corrupt_headers_and_items_without_disclosing_values() {
        let mut db = database().await;
        sqlx::raw_sql(FIXTURE).execute(&mut db).await.unwrap();
        for sql in [
            "UPDATE flight SET slot_count = 1",
            "UPDATE flight SET slot_count = 25",
            "UPDATE flight SET slot_count = 2",
            "UPDATE flight SET slot_count = 4",
            "UPDATE flight SET revision = 0",
            "UPDATE flight SET revision = -1",
            "UPDATE flight SET revealed = -1",
            "UPDATE flight SET revealed = 2",
            "UPDATE flight SET revealed = NULL",
            "UPDATE flight_item SET slot = 4 WHERE slot = 3",
            "UPDATE flight_item SET slot = 2 WHERE slot = 3",
            "UPDATE flight_item SET slot = 0 WHERE slot = 1",
            "UPDATE flight_item SET bottle_id = x'02020202020202020202020202020202' WHERE slot = 1",
            "UPDATE flight_item SET bottle_id = x'01' WHERE slot = 1",
            "UPDATE flight_item SET bottle_id = zeroblob(1048576) WHERE slot = 1",
            "UPDATE flight_item SET bottle_id = 'identity-secret!' WHERE slot = 1",
            "UPDATE flight_item SET rating = -1 WHERE slot = 1",
            "UPDATE flight_item SET rating = 101 WHERE slot = 1",
            "UPDATE flight_item SET rating = 0.5 WHERE slot = 1",
        ] {
            let mut tx = db.begin().await.unwrap();
            sqlx::query(sql).execute(&mut *tx).await.unwrap();
            assert_corrupt(&mut tx).await;
            tx.rollback().await.unwrap();
        }
    }

    #[tokio::test]
    async fn reads_twenty_four_slots_but_never_silently_truncates_extra_rows() {
        let mut db = database().await;
        sqlx::query("INSERT INTO flight (id, slot_count) VALUES (?, 24)")
            .bind(FLIGHT)
            .execute(&mut db)
            .await
            .unwrap();
        sqlx::query(
            "WITH RECURSIVE slots(n) AS (VALUES(24) UNION ALL SELECT n - 1 FROM slots WHERE n > 1)
             INSERT INTO flight_item (flight_id, slot, bottle_id)
             SELECT ?, n, unhex(printf('%032x', n)) FROM slots",
        )
        .bind(FLIGHT)
        .execute(&mut db)
        .await
        .unwrap();
        let flight = read(&mut db, FLIGHT).await.unwrap().unwrap();
        assert_eq!(flight.items.len(), 24);
        for (index, (bottle, rating)) in flight.items.into_iter().enumerate() {
            assert_eq!(bottle, BottleId(((index + 1) as u128).to_be_bytes()));
            assert!(rating.is_none());
        }

        sqlx::query("INSERT INTO flight_item VALUES (?, 25, zeroblob(16), NULL)")
            .bind(FLIGHT)
            .execute(&mut db)
            .await
            .unwrap();
        assert_corrupt(&mut db).await;
    }

    async fn assert_corrupt(db: &mut SqliteConnection) {
        assert!(matches!(
            read(db, FLIGHT).await,
            Err(sqlx::Error::Protocol(message)) if message == "invalid stored flight"
        ));
    }
}
