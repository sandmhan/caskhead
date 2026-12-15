//! Cross-row collector-tool checks for a logical import, before commit.
//!
//! The caller has already checked the strict schema, storage classes, keys,
//! foreign keys, timestamps and NULs, and holds the import transaction.

use super::{JsonCheck, JsonCheckError};
use crate::domain::{
    collectible_set::{MAX_SLOTS, TEXT_BYTES},
    infinity::{InfinityBottle, LedgerEntry},
    valid_text,
};
use sqlx::{Row, SqliteConnection};
use tokio_stream::StreamExt;

fn invalid() -> JsonCheckError {
    JsonCheckError::Invalid("invalid imported collector tools".into())
}

/// Validate complete flights and sets, then replay each infinity ledger.
/// Call only after all imported rows have been inserted in the checked transaction.
pub(crate) async fn validate(db: &mut SqliteConnection) -> JsonCheck<()> {
    // Primary keys and foreign keys have already been checked centrally. The
    // counts, endpoints and distinct positions also detect missing/extra rows.
    let bad_flight: i64 = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM main.flight f LEFT JOIN main.flight_item i ON i.flight_id=f.id
         GROUP BY f.id HAVING f.slot_count NOT BETWEEN 2 AND 24 OR f.revision < 1
         OR f.revealed NOT IN (0,1) OR count(i.slot) != f.slot_count
         OR count(DISTINCT i.slot) != f.slot_count OR min(i.slot) != 1
         OR max(i.slot) != f.slot_count OR count(DISTINCT i.bottle_id) != f.slot_count
         OR sum(CASE WHEN i.rating IS NOT NULL AND (i.rating < 0 OR i.rating > 100) THEN 1 ELSE 0 END) > 0)",
    ).fetch_one(&mut *db).await?;
    let bad_set: i64 = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM main.collectible_set c LEFT JOIN main.slot s ON s.set_id=c.id
         GROUP BY c.id HAVING c.slot_count NOT BETWEEN 1 AND 128 OR c.revision < 1
         OR count(s.position) != c.slot_count OR count(DISTINCT s.position) != c.slot_count
         OR min(s.position) != 1 OR max(s.position) != c.slot_count
         OR count(s.bottle_id) != count(DISTINCT s.bottle_id))",
    )
    .fetch_one(&mut *db)
    .await?;
    if bad_flight != 0 || bad_set != 0 {
        return Err(invalid());
    }

    // Stream a single scan; schema checks already bound name and label lengths.
    {
        let mut rows = sqlx::query(
            "SELECT c.name, s.position, s.label FROM main.collectible_set c
             JOIN main.slot s ON s.set_id=c.id",
        )
        .fetch(&mut *db);
        while let Some(row) = rows.try_next().await? {
            let name: String = row.try_get("name")?;
            let label: String = row.try_get("label")?;
            if !valid_text(&name, TEXT_BYTES) || !valid_text(&label, TEXT_BYTES) {
                return Err(invalid());
            }
            let position: i64 = row.try_get("position")?;
            if position < 1 || position > MAX_SLOTS as i64 {
                return Err(invalid());
            }
        }
    }
    validate_infinity(db).await?;
    validate_source_debits(db).await
}

// Schema 11 records no source revision. Each addition must nevertheless have
// a distinct possible pour of that exact volume, even across different blends.
// Other pours need not appear in a ledger. History replay has already checked
// revision continuity, release identity and the status/volume constraints.
async fn validate_source_debits(db: &mut SqliteConnection) -> JsonCheck<()> {
    // CROSS JOIN fixes SQLite's loop order: look up the predecessor by both
    // key columns rather than rescanning a bottle's history for every state.
    let missing: bool = sqlx::query_scalar(
        "WITH states AS (
            SELECT bottle_id, revision, capacity_ml, remaining_ml, archive_at FROM main.bottle_history
            UNION ALL
            SELECT id, revision, capacity_ml, remaining_ml, archive_at FROM main.bottle
         ), balance AS (
            SELECT bottle_id, volume_ml, 1 AS needed FROM main.infinity_entry WHERE bottle_id IS NOT NULL
            UNION ALL
            SELECT h.bottle_id, h.remaining_ml - s.remaining_ml, -1
            FROM states s CROSS JOIN main.bottle_history h
              ON h.bottle_id = s.bottle_id AND h.revision = s.revision - 1
            WHERE h.status = 'opened' AND h.archive_at IS NULL AND s.archive_at IS NULL
              AND h.capacity_ml = s.capacity_ml AND h.remaining_ml > s.remaining_ml
         ) SELECT EXISTS(
            SELECT 1 FROM balance GROUP BY bottle_id, volume_ml HAVING sum(needed) > 0
         )",
    )
    .fetch_one(db)
    .await?;
    if missing {
        return Err(invalid());
    }
    Ok(())
}

async fn validate_infinity(db: &mut SqliteConnection) -> JsonCheck<()> {
    let mut current: Option<(Vec<u8>, i64, i64, InfinityBottle<()>)> = None;
    let mut rows = sqlx::query(
        "SELECT h.id, h.name, h.capacity_ml, h.revision, e.position, e.volume_ml,
                e.bottle_id, e.source_name, e.abv_bp
         FROM main.infinity h LEFT JOIN main.infinity_entry e ON e.infinity_id=h.id
         ORDER BY h.id, e.position",
    )
    .fetch(db);
    while let Some(row) = rows.try_next().await? {
        let id: Vec<u8> = row.try_get("id")?;
        if current
            .as_ref()
            .is_none_or(|(previous, ..)| *previous != id)
        {
            if let Some((_, revision, last, _)) = current.take()
                && last != revision - 1
            {
                return Err(invalid());
            }
            let name: String = row.try_get("name")?;
            let revision: i64 = row.try_get("revision")?;
            let capacity: i64 = row.try_get("capacity_ml")?;
            if !valid_text(&name, TEXT_BYTES) || revision < 1 {
                return Err(invalid());
            }
            let capacity = u32::try_from(capacity).map_err(|_| invalid())?;
            let blend = InfinityBottle::new(capacity).map_err(|_| invalid())?;
            current = Some((id.clone(), revision, 0, blend));
        }
        let (_, revision, last, blend) = current.as_mut().ok_or_else(invalid)?;
        let entry_position: Option<i64> = row.try_get("position")?;
        if let Some(next) = entry_position {
            if last.checked_add(1) != Some(next) || next >= *revision {
                return Err(invalid());
            }
            let volume: i64 = row.try_get("volume_ml")?;
            let volume_ml = u32::try_from(volume).map_err(|_| invalid())?;
            let bottle: Option<Vec<u8>> = row.try_get("bottle_id")?;
            let name: Option<String> = row.try_get("source_name")?;
            let abv: Option<i64> = row.try_get("abv_bp")?;
            let entry = match (bottle, name, abv) {
                (None, None, None) => LedgerEntry::Withdraw { volume_ml },
                (Some(_), Some(name), Some(abv)) if valid_text(&name, TEXT_BYTES) => {
                    LedgerEntry::Add {
                        source: (),
                        volume_ml,
                        abv_bp: u16::try_from(abv).map_err(|_| invalid())?,
                    }
                }
                _ => return Err(invalid()),
            };
            blend.apply(entry).map_err(|_| invalid())?;
            *last = next;
        }
    }
    if let Some((_, revision, last, _)) = current
        && last != revision - 1
    {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate;
    use sqlx::{Connection, SqliteConnection};

    async fn fixture() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("\
            CREATE TABLE bottle(id BLOB PRIMARY KEY, revision INTEGER, capacity_ml INTEGER, remaining_ml INTEGER, archive_at TEXT);\
            CREATE TABLE bottle_history(bottle_id BLOB, revision INTEGER, capacity_ml INTEGER, remaining_ml INTEGER, archive_at TEXT, status TEXT);\
            INSERT INTO bottle VALUES(zeroblob(16),2,100,0,NULL);\
            INSERT INTO bottle_history VALUES(zeroblob(16),1,100,100,NULL,'opened');\
            CREATE TABLE flight(id BLOB PRIMARY KEY, slot_count INTEGER, revealed INTEGER, revision INTEGER);\
            CREATE TABLE flight_item(flight_id BLOB, slot INTEGER, bottle_id BLOB, rating INTEGER);\
            CREATE TABLE collectible_set(id BLOB PRIMARY KEY, name TEXT, slot_count INTEGER, revision INTEGER);\
            CREATE TABLE slot(set_id BLOB, position INTEGER, label TEXT, bottle_id BLOB);\
            CREATE TABLE infinity(id BLOB PRIMARY KEY, name TEXT, capacity_ml INTEGER, revision INTEGER);\
            CREATE TABLE infinity_entry(infinity_id BLOB, position INTEGER, volume_ml INTEGER, bottle_id BLOB, source_name TEXT, abv_bp INTEGER);\
            INSERT INTO flight VALUES(zeroblob(16), 2, 0, 1);\
            INSERT INTO flight_item VALUES(zeroblob(16),1,zeroblob(16),NULL),(zeroblob(16),2,x'01010101010101010101010101010101',100);\
            INSERT INTO collectible_set VALUES(zeroblob(16),'Set',2,1);\
            INSERT INTO slot VALUES(zeroblob(16),1,'One',NULL),(zeroblob(16),2,'Two',NULL);\
            INSERT INTO infinity VALUES(zeroblob(16),'Blend',100,3);\
            INSERT INTO infinity_entry VALUES(zeroblob(16),1,100,zeroblob(16),'Source',4000),(zeroblob(16),2,50,NULL,NULL,NULL);")
            .execute(&mut db).await.unwrap();
        db
    }

    #[tokio::test]
    async fn accepts_complete_tools() {
        let mut db = fixture().await;
        validate(&mut db).await.unwrap();
    }

    #[tokio::test]
    async fn replays_long_ledger_through_last_entry() {
        let mut db = fixture().await;
        sqlx::raw_sql(
            "DELETE FROM infinity_entry; UPDATE infinity SET revision=131;
            DELETE FROM bottle_history; UPDATE bottle SET revision=66;
            WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<65)
            INSERT INTO bottle_history SELECT zeroblob(16),x,100,66-x,NULL,'opened' FROM n;
            WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<130)
            INSERT INTO infinity_entry SELECT zeroblob(16), x, 1,
                CASE WHEN x%2=1 THEN zeroblob(16) END,
                CASE WHEN x%2=1 THEN 'Source' END,
                CASE WHEN x%2=1 THEN 4000 END FROM n;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        validate(&mut db).await.unwrap();
        sqlx::query("UPDATE infinity_entry SET volume_ml=2 WHERE position=130")
            .execute(&mut db)
            .await
            .unwrap();
        assert!(validate(&mut db).await.is_err());
    }

    #[tokio::test]
    async fn rejects_incomplete_and_invalid_tools() {
        for change in [
            "DELETE FROM flight_item WHERE slot=2",
            "UPDATE flight_item SET slot=3 WHERE slot=2",
            "UPDATE flight_item SET bottle_id=zeroblob(16) WHERE slot=2",
            "UPDATE flight_item SET rating=101 WHERE slot=2",
            "DELETE FROM slot WHERE position=2",
            "UPDATE slot SET position=3 WHERE position=2",
            "UPDATE slot SET label=char(9) WHERE position=2",
            "UPDATE slot SET bottle_id=zeroblob(16)",
            "UPDATE collectible_set SET name=char(9)",
            "UPDATE bottle_history SET status='sealed'",
            "UPDATE bottle_history SET archive_at='2024-02-29 12:34:56'",
            "UPDATE bottle SET capacity_ml=200",
            "UPDATE infinity SET revision=4",
            "UPDATE infinity_entry SET position=3 WHERE position=2",
            "UPDATE infinity_entry SET volume_ml=101 WHERE position=2",
            "UPDATE infinity_entry SET volume_ml=101 WHERE position=1",
            "UPDATE infinity_entry SET source_name=char(9) WHERE position=1",
            "UPDATE infinity_entry SET abv_bp=NULL WHERE position=1",
            "UPDATE infinity_entry SET abv_bp=10001 WHERE position=1",
            "UPDATE infinity_entry SET volume_ml=0 WHERE position=1",
        ] {
            let mut db = fixture().await;
            sqlx::query(change).execute(&mut db).await.unwrap();
            assert!(validate(&mut db).await.is_err(), "accepted {change}");
        }
    }
}
