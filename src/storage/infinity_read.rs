//! Read a persisted infinity ledger without consulting live bottle labels.

use crate::domain::{
    BottleId,
    infinity::{InfinityBottle, LedgerEntry, Source},
    valid_text,
};
use sqlx::{QueryBuilder, Sqlite, SqliteConnection};

const BATCH_SIZE: i64 = 128;

// Check storage classes and byte lengths before values reach SQLx. Use an
// explicit withdrawal flag so malformed addition fields projected to NULL
// cannot be mistaken for a withdrawal.
const HEADER_SQL: &str = "
    SELECT CASE WHEN typeof(name) = 'text' AND octet_length(name) <= 512 THEN name ELSE '' END,
           CASE WHEN typeof(capacity_ml) = 'integer' THEN capacity_ml ELSE 0 END,
           CASE WHEN typeof(revision) = 'integer' THEN revision ELSE 0 END
    FROM infinity WHERE id = ?";
const ENTRY_SQL: &str = "
    SELECT CASE WHEN typeof(position) = 'integer' THEN position ELSE 0 END,
           CASE WHEN typeof(volume_ml) = 'integer' THEN volume_ml ELSE 0 END,
           bottle_id IS NULL AND source_name IS NULL AND abv_bp IS NULL,
           CASE WHEN typeof(bottle_id) = 'blob' AND octet_length(bottle_id) = 16 THEN bottle_id END,
           CASE WHEN typeof(source_name) = 'text' AND octet_length(source_name) <= 512 THEN source_name END,
           CASE WHEN typeof(abv_bp) = 'integer' THEN abv_bp END
    FROM infinity_entry WHERE infinity_id = ";

type EntryRow = (
    i64,
    i64,
    bool,
    Option<[u8; 16]>,
    Option<String>,
    Option<i64>,
);

/// Header and derived contents reconstructed from a single ledger snapshot.
pub(crate) struct Stored {
    pub name: String,
    pub revision: i64,
    pub blend: InfinityBottle<Source>,
}

/// Rebuild one blend, or return `None` only if its header is absent. The caller
/// must hold the same SQLite transaction across the header and all entry reads.
/// Any invalid ledger fails the entire read; replay never loads live labels.
pub(crate) async fn read(db: &mut SqliteConnection, id: [u8; 16]) -> sqlx::Result<Option<Stored>> {
    let header = sqlx::query_as::<_, (String, i64, i64)>(HEADER_SQL)
        .bind(id)
        .fetch_optional(&mut *db)
        .await
        .map_err(|_| invalid_stored())?;
    let Some((name, capacity_ml, revision)) = header else {
        return Ok(None);
    };
    if !valid_text(&name, 512) || revision < 1 {
        return Err(invalid_stored());
    }
    let capacity_ml = u32::try_from(capacity_ml).map_err(|_| invalid_stored())?;
    let mut blend = InfinityBottle::new(capacity_ml).map_err(|_| invalid_stored())?;
    let mut position = 0_i64;
    loop {
        let mut query = QueryBuilder::<Sqlite>::new(ENTRY_SQL);
        query.push_bind(id);
        if position != 0 {
            // Seek by the composite key. Overlap one row so a duplicate at
            // the page boundary cannot be skipped. The first page starts at
            // the very beginning to detect NULL and nonpositive positions.
            query.push(" AND position >= ").push_bind(position);
        }
        query
            .push(" ORDER BY position LIMIT ")
            .push_bind(BATCH_SIZE);
        let rows = query
            .build_query_as::<EntryRow>()
            .fetch_all(&mut *db)
            .await
            .map_err(|_| invalid_stored())?;
        let end = rows.len() < BATCH_SIZE as usize;
        let mut rows = rows.into_iter();
        if position != 0 && rows.next().map(|row| row.0) != Some(position) {
            return Err(invalid_stored());
        }
        for row in rows {
            let next = row.0;
            if next >= revision || position.checked_add(1) != Some(next) {
                return Err(invalid_stored());
            }
            blend
                .apply(decode_entry(row)?)
                .map_err(|_| invalid_stored())?;
            position = next;
        }
        if end {
            break;
        }
    }
    if position != revision - 1 {
        return Err(invalid_stored());
    }
    Ok(Some(Stored {
        name,
        revision,
        blend,
    }))
}

fn decode_entry(
    (_, volume_ml, withdrawal, bottle, name, abv_bp): EntryRow,
) -> sqlx::Result<LedgerEntry<Source>> {
    let volume_ml = u32::try_from(volume_ml).map_err(|_| invalid_stored())?;
    match (withdrawal, bottle, name, abv_bp) {
        (true, None, None, None) => Ok(LedgerEntry::Withdraw { volume_ml }),
        (false, Some(bottle), Some(name), Some(abv_bp)) if valid_text(&name, 512) => {
            let abv_bp = u16::try_from(abv_bp).map_err(|_| invalid_stored())?;
            Ok(LedgerEntry::Add {
                source: Source {
                    bottle: BottleId(bottle),
                    name,
                },
                volume_ml,
                abv_bp,
            })
        }
        _ => Err(invalid_stored()),
    }
}

fn invalid_stored() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored infinity ledger".into())
}

#[cfg(test)]
mod tests {
    use super::read;
    use crate::domain::{BottleId, infinity::Ratio};
    use sqlx::{Connection, SqliteConnection};

    const ID: [u8; 16] = [0; 16];
    const ENTRIES: &str = "
        INSERT INTO infinity VALUES (zeroblob(16), 'Test blend', 3, 4);
        INSERT INTO infinity_entry VALUES
            (zeroblob(16), 3, 1, NULL, NULL, NULL),
            (zeroblob(16), 1, 1, zeroblob(16), 'Original label', 4000),
            (zeroblob(16), 2, 2, zeroblob(16), 'Renamed label', 6000);";

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        // Relax production constraints to exercise the corruption checks. No
        // bottle or release table: all replay inputs come from the ledger.
        sqlx::raw_sql(
            "CREATE TABLE infinity (id BLOB PRIMARY KEY, name ANY, capacity_ml ANY, revision ANY) STRICT;
             CREATE TABLE infinity_entry (
                 infinity_id BLOB NOT NULL, position ANY, volume_ml ANY,
                 bottle_id ANY, source_name ANY, abv_bp ANY
             ) STRICT;
             CREATE INDEX entries ON infinity_entry (infinity_id, position);",
        )
        .execute(&mut db)
        .await
        .unwrap();
        db
    }

    async fn load(db: &mut SqliteConnection) -> sqlx::Result<Option<super::Stored>> {
        let mut tx = db.begin().await?;
        let stored = read(&mut tx, ID).await?;
        tx.commit().await?;
        Ok(stored)
    }

    #[tokio::test]
    async fn missing_is_distinct_from_an_empty_ledger() {
        let mut db = database().await;
        assert!(load(&mut db).await.unwrap().is_none());
        sqlx::raw_sql(
            "INSERT INTO infinity VALUES (zeroblob(16), 'Empty', 4294967295, 1);
             INSERT INTO infinity_entry VALUES (x'01010101010101010101010101010101', 1, 1, NULL, NULL, NULL);",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let stored = load(&mut db).await.unwrap().unwrap();
        assert_eq!(stored.name, "Empty");
        assert_eq!(stored.revision, 1);
        assert_eq!(stored.blend.capacity_ml(), u32::MAX);
        assert_eq!(stored.blend.remaining_ml(), 0);
        assert!(stored.blend.abv_bp().is_none());
        assert_eq!(stored.blend.composition().len(), 0);
    }

    fn ratio(value: &Ratio) -> (String, String) {
        (value.numerator_decimal(), value.denominator_decimal())
    }

    #[tokio::test]
    async fn replays_proportional_withdrawal_from_ordered_source_snapshots() {
        let mut db = database().await;
        sqlx::raw_sql(ENTRIES).execute(&mut db).await.unwrap();
        let stored = load(&mut db).await.unwrap().unwrap();
        assert_eq!(stored.name, "Test blend");
        assert_eq!(stored.revision, 4);
        assert_eq!(stored.blend.remaining_ml(), 2);
        assert_eq!(
            ratio(stored.blend.abv_bp().unwrap()),
            ("16000".into(), "3".into())
        );
        let mut composition = stored.blend.composition();
        let first = composition.next().unwrap();
        let second = composition.next().unwrap();
        assert_eq!(first.source().bottle, BottleId(ID));
        assert_eq!(second.source().bottle, BottleId(ID));
        assert_eq!(first.source().name, "Original label");
        assert_eq!(second.source().name, "Renamed label");
        assert_eq!(first.abv_bp(), 4000);
        assert_eq!(second.abv_bp(), 6000);
        assert_eq!(ratio(first.remaining_ml()), ("2".into(), "3".into()));
        assert_eq!(ratio(second.remaining_ml()), ("4".into(), "3".into()));
        assert!(composition.next().is_none());
    }

    #[tokio::test]
    async fn replays_drains_and_refills_across_batches() {
        let mut db = database().await;
        let batch = super::BATCH_SIZE;
        // End each pair with a full drain; the only remaining contribution
        // should be the final refill, whose recorded ABV is known zero.
        let cycle_entries = 2 * batch;
        sqlx::query("INSERT INTO infinity VALUES (zeroblob(16), 'Refilled', 1, ?)")
            .bind(cycle_entries + 2)
            .execute(&mut db)
            .await
            .unwrap();
        sqlx::query(
            "WITH RECURSIVE positions(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM positions WHERE n < ?)
             INSERT INTO infinity_entry
             SELECT zeroblob(16), n, 1,
                    CASE WHEN n % 2 = 1 THEN zeroblob(16) END,
                    CASE WHEN n % 2 = 1 THEN 'Drained' END,
                    CASE WHEN n % 2 = 1 THEN 10000 END
             FROM positions ORDER BY n DESC",
        )
        .bind(cycle_entries)
        .execute(&mut db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO infinity_entry VALUES (zeroblob(16), ?, 1, zeroblob(16), 'Refill', 0)",
        )
        .bind(cycle_entries + 1)
        .execute(&mut db)
        .await
        .unwrap();

        let stored = load(&mut db).await.unwrap().unwrap();
        assert_eq!(stored.revision, cycle_entries + 2);
        assert_eq!(stored.blend.remaining_ml(), 1);
        assert_eq!(
            ratio(stored.blend.abv_bp().unwrap()),
            ("0".into(), "1".into())
        );
        let mut composition = stored.blend.composition();
        let refill = composition.next().unwrap();
        assert_eq!(refill.source().name, "Refill");
        assert_eq!(ratio(refill.remaining_ml()), ("1".into(), "1".into()));
        assert!(composition.next().is_none());

        // Even if the revision matches the range of positions, an extra row
        // duplicating the last position of the first batch must be rejected.
        sqlx::query("INSERT INTO infinity_entry SELECT * FROM infinity_entry WHERE position = ?")
            .bind(batch)
            .execute(&mut db)
            .await
            .unwrap();
        assert_invalid(&mut db, "duplicate at the batch boundary").await;
    }

    #[tokio::test]
    async fn rejects_malformed_or_impossible_ledgers() {
        let mut db = database().await;
        sqlx::raw_sql(ENTRIES).execute(&mut db).await.unwrap();
        for mutation in [
            "UPDATE infinity SET name = replace(hex(zeroblob(257)), '00', 'é')",
            "UPDATE infinity SET name = char(8195)",
            "UPDATE infinity SET name = cast(x'ff' AS TEXT)",
            "UPDATE infinity SET capacity_ml = 4294967296",
            "UPDATE infinity SET capacity_ml = 0",
            "UPDATE infinity SET revision = 0",
            "UPDATE infinity SET revision = '4'",
            "UPDATE infinity SET revision = 2",
            "UPDATE infinity SET revision = 5",
            "UPDATE infinity_entry SET position = 4 WHERE position = 2",
            "UPDATE infinity_entry SET position = 0 WHERE position = 3",
            "UPDATE infinity_entry SET position = NULL WHERE position = 3",
            "UPDATE infinity_entry SET position = 1.5 WHERE position = 2",
            "UPDATE infinity_entry SET position = 1 WHERE position = 2",
            "UPDATE infinity_entry SET volume_ml = 0 WHERE position = 3",
            "UPDATE infinity_entry SET volume_ml = 4294967297 WHERE position = 3",
            "UPDATE infinity_entry SET volume_ml = 0.5 WHERE position = 3",
            "UPDATE infinity_entry SET volume_ml = 3 WHERE position = 2",
            "UPDATE infinity_entry SET volume_ml = 4 WHERE position = 3",
            "UPDATE infinity_entry SET bottle_id = zeroblob(1048576) WHERE position = 3",
            "UPDATE infinity_entry SET bottle_id = x'00' WHERE position = 1",
            "UPDATE infinity_entry SET source_name = printf('%01048576d', 0) WHERE position = 3",
            "UPDATE infinity_entry SET source_name = 'label' || char(0) WHERE position = 1",
            "UPDATE infinity_entry SET source_name = NULL WHERE position = 1",
            "UPDATE infinity_entry SET source_name = cast(x'ff' AS TEXT) WHERE position = 1",
            "UPDATE infinity_entry SET abv_bp = x'00' WHERE position = 3",
            "UPDATE infinity_entry SET abv_bp = -1 WHERE position = 1",
            "UPDATE infinity_entry SET abv_bp = 10001 WHERE position = 1",
        ] {
            let mut tx = db.begin().await.unwrap();
            sqlx::query(mutation).execute(&mut *tx).await.unwrap();
            assert_invalid(&mut tx, mutation).await;
            tx.rollback().await.unwrap();
        }
    }

    async fn assert_invalid(db: &mut SqliteConnection, context: &str) {
        assert!(
            matches!(load(db).await, Err(sqlx::Error::Protocol(message)) if message == "invalid stored infinity ledger"),
            "accepted {context}"
        );
    }
}
