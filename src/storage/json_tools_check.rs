//! Cross-row collector-tool checks for a logical import, before commit.
//!
//! The caller has already checked the strict schema, storage classes, keys,
//! foreign keys, timestamps and NULs, and holds the import transaction.

use crate::domain::{
    collectible_set::{MAX_SLOTS, TEXT_BYTES},
    infinity::{InfinityBottle, LedgerEntry},
    valid_text,
};
use sqlx::{Row, SqliteConnection};

const PAGE: i64 = 128;

fn invalid() -> sqlx::Error {
    sqlx::Error::Protocol("invalid imported collector tools".into())
}

/// Validate complete flights and sets, then replay each infinity ledger.
/// Call only after all imported rows have been inserted in the checked transaction.
pub(crate) async fn validate(db: &mut SqliteConnection) -> sqlx::Result<()> {
    // Primary keys and foreign keys have already been checked centrally. The
    // counts, endpoints and distinct positions also detect missing/extra rows.
    let bad_flight: i64 = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM flight f LEFT JOIN flight_item i ON i.flight_id=f.id
         GROUP BY f.id HAVING f.slot_count NOT BETWEEN 2 AND 24 OR f.revision < 1
         OR f.revealed NOT IN (0,1) OR count(i.slot) != f.slot_count
         OR count(DISTINCT i.slot) != f.slot_count OR min(i.slot) != 1
         OR max(i.slot) != f.slot_count OR count(DISTINCT i.bottle_id) != f.slot_count
         OR sum(CASE WHEN i.rating IS NOT NULL AND (i.rating < 0 OR i.rating > 100) THEN 1 ELSE 0 END) > 0)",
    ).fetch_one(&mut *db).await?;
    let bad_set: i64 = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM collectible_set c LEFT JOIN slot s ON s.set_id=c.id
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

    // Keyset pages bound memory regardless of collection size. CASE avoids
    // materializing oversized untrusted strings even if constraints changed.
    let mut cursor: Option<Vec<u8>> = None;
    let mut position = 0_i64;
    loop {
        let rows = sqlx::query(
            "SELECT c.id, s.position,
                    CASE WHEN octet_length(c.name)<=512 THEN c.name ELSE '' END AS name,
                    CASE WHEN octet_length(s.label)<=512 THEN s.label ELSE '' END AS label
             FROM collectible_set c JOIN slot s ON s.set_id=c.id
             WHERE (?1 IS NULL OR c.id>?1 OR (c.id=?1 AND s.position>?2))
             ORDER BY c.id, s.position LIMIT ?3",
        )
        .bind(&cursor)
        .bind(position)
        .bind(PAGE)
        .fetch_all(&mut *db)
        .await?;
        let end = rows.len() < PAGE as usize;
        for row in rows {
            let name: String = row.try_get("name")?;
            let label: String = row.try_get("label")?;
            if !valid_text(&name, TEXT_BYTES) || !valid_text(&label, TEXT_BYTES) {
                return Err(invalid());
            }
            cursor = Some(row.try_get("id")?);
            position = row.try_get("position")?;
            if position < 1 || position > MAX_SLOTS as i64 {
                return Err(invalid());
            }
        }
        if end {
            break;
        }
    }
    validate_infinity(db).await
}

async fn validate_infinity(db: &mut SqliteConnection) -> sqlx::Result<()> {
    let mut cursor: Option<Vec<u8>> = None;
    let mut position = 0_i64;
    let mut current: Option<(Vec<u8>, i64, i64, InfinityBottle<()>)> = None;
    loop {
        let rows = sqlx::query(
            "SELECT h.id, CASE WHEN octet_length(h.name)<=512 THEN h.name ELSE '' END AS name,
                    h.capacity_ml, h.revision, e.position, e.volume_ml, e.bottle_id,
                    CASE WHEN e.source_name IS NULL THEN NULL
                         WHEN octet_length(e.source_name)<=512 THEN e.source_name ELSE '' END AS source_name,
                    e.abv_bp
             FROM infinity h LEFT JOIN infinity_entry e ON e.infinity_id=h.id
             WHERE (?1 IS NULL OR h.id>?1 OR (h.id=?1 AND coalesce(e.position,0)>?2))
             ORDER BY h.id, e.position LIMIT ?3",
        ).bind(&cursor).bind(position).bind(PAGE).fetch_all(&mut *db).await?;
        let end = rows.len() < PAGE as usize;
        for row in rows {
            let id: Vec<u8> = row.try_get("id")?;
            if current
                .as_ref()
                .is_none_or(|(previous, ..)| *previous != id)
            {
                if let Some((_, revision, last, _)) = current.take() {
                    if last != revision - 1 {
                        return Err(invalid());
                    }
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
            cursor = Some(id);
            position = entry_position.unwrap_or(0);
        }
        if end {
            break;
        }
    }
    if let Some((_, revision, last, _)) = current {
        if last != revision - 1 {
            return Err(invalid());
        }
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
    async fn replays_across_page_boundaries() {
        let mut db = fixture().await;
        sqlx::raw_sql(
            "DELETE FROM infinity_entry; UPDATE infinity SET revision=131;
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
