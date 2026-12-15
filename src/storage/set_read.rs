//! Private reads of collectible sets and their current bottle links.

use crate::domain::{BottleId, valid_text};
use sqlx::SqliteConnection;
use std::collections::HashSet;

const MAX_SLOTS: usize = 128;
const LABEL_BYTES: usize = 512;
const TIMESTAMP_BYTES: usize = 64;

// Keep headers with missing slots so they fail validation, not appear absent.
// Guard storage classes and sizes before SQLx materializes values. A failed
// bottle join must not be mistaken for an intentionally empty slot.
const SELECT: &str = "
    SELECT CASE WHEN typeof(c.name) = 'text' AND octet_length(c.name) <= ?1 THEN c.name ELSE '' END,
           CASE WHEN typeof(c.slot_count) = 'integer' THEN c.slot_count ELSE 0 END,
           CASE WHEN typeof(c.revision) = 'integer' THEN c.revision ELSE 0 END,
           CASE WHEN typeof(c.created_at) = 'text' AND octet_length(c.created_at) <= ?2
                THEN c.created_at ELSE '' END,
           CASE WHEN typeof(s.position) = 'integer' THEN s.position ELSE 0 END,
           CASE WHEN typeof(s.label) = 'text' AND octet_length(s.label) <= ?1 THEN s.label ELSE '' END,
           s.bottle_id IS NULL,
           b.id,
           CASE WHEN b.archive_at IS NULL THEN NULL
                WHEN typeof(b.archive_at) = 'text' AND octet_length(b.archive_at) <= ?2
                THEN b.archive_at ELSE '' END
    FROM collectible_set AS c
    LEFT JOIN slot AS s ON s.set_id = c.id
    LEFT JOIN bottle AS b ON b.id = CASE WHEN typeof(s.bottle_id) = 'blob'
                                         AND octet_length(s.bottle_id) = 16 THEN s.bottle_id END
    WHERE c.id = ?3
    ORDER BY s.position
    LIMIT ?4";

type StoredRow = (
    String,
    i64,
    i64,
    String,
    i64,
    String,
    bool,
    Option<[u8; 16]>,
    Option<String>,
);

/// Private set header and slots from one SQLite snapshot.
pub(crate) struct StoredSet {
    pub(crate) id: [u8; 16],
    pub(crate) name: String,
    pub(crate) revision: i64,
    pub(crate) slot_count: usize,
    pub(crate) created_at: String,
    /// Exact labels (including duplicates), in one-based position order.
    pub(crate) slots: Vec<StoredSlot>,
    /// Number of slots linked to unarchived physical bottles in this snapshot.
    pub(crate) active_count: usize,
}

/// One set position; a linked bottle remains visible after archive.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StoredSlot {
    pub(crate) position: usize,
    pub(crate) label: String,
    pub(crate) bottle_id: Option<BottleId>,
    /// False for unlinked slots and for links to unarchived bottles.
    pub(crate) archived: bool,
}

/// Read the entire set in one statement on the caller's connection or open
/// transaction. `None` means the header is absent; corrupt or incomplete
/// positions and broken links fail the whole read. Archive state reflects the
/// bottle in this snapshot, independently of the set's revision.
pub(crate) async fn read(
    db: &mut SqliteConnection,
    id: [u8; 16],
) -> sqlx::Result<Option<StoredSet>> {
    let rows = sqlx::query_as::<_, StoredRow>(SELECT)
        .bind(LABEL_BYTES as i64)
        .bind(TIMESTAMP_BYTES as i64)
        .bind(id)
        // Look ahead one row so overflow cannot look like a complete set.
        .bind((MAX_SLOTS + 1) as i64)
        .fetch_all(db)
        .await
        .map_err(|_| invalid_stored())?;
    decode(id, rows)
}

fn decode(id: [u8; 16], rows: Vec<StoredRow>) -> sqlx::Result<Option<StoredSet>> {
    let Some((name, slot_count, revision, created_at, ..)) = rows.first() else {
        return Ok(None);
    };
    if !(1..=MAX_SLOTS).contains(&rows.len())
        || *slot_count != rows.len() as i64
        || *revision < 1
        || !valid_text(name, LABEL_BYTES)
        || !valid_text(created_at, TIMESTAMP_BYTES)
    {
        return Err(invalid_stored());
    }
    let mut set = StoredSet {
        id,
        name: name.clone(),
        revision: *revision,
        slot_count: rows.len(),
        created_at: created_at.clone(),
        slots: Vec::with_capacity(rows.len()),
        active_count: 0,
    };
    let mut seen = HashSet::with_capacity(rows.len());
    for (index, (_, _, _, _, position, label, empty, bottle_id, archive_at)) in
        rows.into_iter().enumerate()
    {
        if position != (index + 1) as i64 || !valid_text(&label, LABEL_BYTES) {
            return Err(invalid_stored());
        }
        match (empty, bottle_id, archive_at.as_deref()) {
            (true, None, None) => (),
            (false, Some(bottle), archive) => {
                if !seen.insert(bottle)
                    || archive.is_some_and(|value| !valid_text(value, TIMESTAMP_BYTES))
                {
                    return Err(invalid_stored());
                }
                if archive.is_none() {
                    set.active_count += 1;
                }
            }
            _ => return Err(invalid_stored()),
        }
        set.slots.push(StoredSlot {
            position: index + 1,
            label,
            bottle_id: bottle_id.map(BottleId),
            archived: archive_at.is_some(),
        });
    }
    Ok(Some(set))
}

fn invalid_stored() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored collectible set".into())
}

#[cfg(test)]
mod tests {
    use super::{StoredSet, StoredSlot, read};
    use crate::domain::BottleId;
    use sqlx::{Connection, SqliteConnection};

    const ID: [u8; 16] = [0; 16];
    const FIXTURE: &str = "
        INSERT INTO collectible_set (id, name, slot_count, revision)
        VALUES (zeroblob(16), ' Sample set ', 2, 7);
        INSERT INTO bottle (id) VALUES (zeroblob(16)), (x'01010101010101010101010101010101');
        INSERT INTO slot VALUES (zeroblob(16), 2, ' Label ', NULL),
                                (zeroblob(16), 1, ' Label ', zeroblob(16));";

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        // Keep the storage layout but relax constraints so tests can insert
        // corruption normally prevented by the schema and write path.
        sqlx::raw_sql(
            "CREATE TABLE collectible_set (
                 id BLOB PRIMARY KEY, name ANY, slot_count ANY, revision ANY DEFAULT 1,
                 created_at ANY DEFAULT CURRENT_TIMESTAMP
             ) STRICT;
             CREATE TABLE slot (set_id BLOB, position ANY, label ANY, bottle_id ANY) STRICT;
             CREATE INDEX slot_order ON slot (set_id, position);
             CREATE TABLE bottle (id BLOB PRIMARY KEY, archive_at ANY) STRICT;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        db
    }

    async fn load(db: &mut SqliteConnection) -> sqlx::Result<Option<StoredSet>> {
        let mut snapshot = db.begin().await?;
        let stored = read(&mut snapshot, ID).await?;
        snapshot.commit().await?;
        Ok(stored)
    }

    #[tokio::test]
    async fn derives_completion_and_keeps_archived_links_in_order() {
        let mut db = database().await;
        sqlx::raw_sql(FIXTURE).execute(&mut db).await.unwrap();
        sqlx::raw_sql(
            "INSERT INTO collectible_set VALUES (unhex(printf('%032x', 1)), 'Other set', 1, 1, CURRENT_TIMESTAMP);
             INSERT INTO slot VALUES (unhex(printf('%032x', 1)), 1, 'Other label', zeroblob(16));
             UPDATE collectible_set SET created_at = '2026-05-01 00:00:00' WHERE id = zeroblob(16);",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let initial = load(&mut db).await.unwrap().unwrap();
        assert_eq!(initial.id, ID);
        assert_eq!(initial.name, " Sample set ");
        assert_eq!(initial.revision, 7);
        assert_eq!(initial.slot_count, 2);
        assert_eq!(initial.created_at, "2026-05-01 00:00:00");
        assert_eq!(initial.active_count, 1);
        assert_eq!(
            initial.slots,
            [
                StoredSlot {
                    position: 1,
                    label: " Label ".into(),
                    bottle_id: Some(BottleId(ID)),
                    archived: false,
                },
                StoredSlot {
                    position: 2,
                    label: " Label ".into(),
                    bottle_id: None,
                    archived: false,
                },
            ]
        );

        let mut tx = db.begin().await.unwrap();
        sqlx::raw_sql(
            "UPDATE slot SET bottle_id = x'01010101010101010101010101010101'
             WHERE set_id = zeroblob(16) AND position = 2;
             UPDATE collectible_set SET revision = 8 WHERE id = zeroblob(16);",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        // The reader must see the caller's own uncommitted changes.
        let complete = read(&mut tx, ID).await.unwrap().unwrap();
        assert_eq!(complete.active_count, 2);
        assert_eq!(complete.revision, 8);
        assert_eq!(complete.slots[1].bottle_id, Some(BottleId([1; 16])));
        tx.commit().await.unwrap();

        sqlx::query("UPDATE bottle SET archive_at = CURRENT_TIMESTAMP WHERE id = zeroblob(16)")
            .execute(&mut db)
            .await
            .unwrap();
        let archived = load(&mut db).await.unwrap().unwrap();
        assert_eq!(archived.active_count, 1);
        assert_eq!(archived.revision, complete.revision);
        assert_eq!(archived.slots[0].bottle_id, Some(BottleId(ID)));
        assert!(archived.slots[0].archived);
        assert_eq!(archived.slots[1], complete.slots[1]);

        sqlx::query("UPDATE bottle SET archive_at = NULL WHERE id = zeroblob(16)")
            .execute(&mut db)
            .await
            .unwrap();
        let restored = load(&mut db).await.unwrap().unwrap();
        assert_eq!(restored.active_count, 2);
        assert_eq!(restored.revision, complete.revision);
        assert_eq!(restored.slots, complete.slots);
    }

    #[tokio::test]
    async fn distinguishes_missing_set_and_missing_slots() {
        let mut db = database().await;
        assert!(load(&mut db).await.unwrap().is_none());
        sqlx::query("INSERT INTO collectible_set (id, name, slot_count) VALUES (?, 'Empty', 1)")
            .bind(ID)
            .execute(&mut db)
            .await
            .unwrap();
        assert_invalid(&mut db, "no slots").await;
        sqlx::query("INSERT INTO slot VALUES (?, 1, 'Unlinked', NULL)")
            .bind(ID)
            .execute(&mut db)
            .await
            .unwrap();
        let unlinked = load(&mut db).await.unwrap().unwrap();
        assert_eq!(unlinked.active_count, 0);
        assert_eq!(unlinked.slots[0].bottle_id, None);
        assert!(!unlinked.slots[0].archived);
    }

    #[tokio::test]
    async fn rejects_corrupt_headers_positions_labels_and_links() {
        let mut db = database().await;
        sqlx::raw_sql(FIXTURE).execute(&mut db).await.unwrap();
        for mutation in [
            "UPDATE collectible_set SET slot_count = 0",
            "UPDATE collectible_set SET slot_count = 129",
            "UPDATE collectible_set SET slot_count = '2'",
            "UPDATE collectible_set SET slot_count = 3",
            "UPDATE collectible_set SET revision = 0",
            "UPDATE collectible_set SET revision = 1.5",
            "UPDATE collectible_set SET name = char(8195)",
            "UPDATE collectible_set SET name = cast(x'ff' AS TEXT)",
            "UPDATE collectible_set SET name = printf('%01048576d', 0)",
            "UPDATE collectible_set SET created_at = NULL",
            "DELETE FROM slot WHERE position = 1",
            "UPDATE slot SET position = 3 WHERE position = 2",
            "UPDATE slot SET position = 1 WHERE position = 2",
            "UPDATE slot SET position = '2' WHERE position = 2",
            "UPDATE slot SET position = NULL WHERE position = 2",
            "UPDATE slot SET label = 'hidden' || char(0) WHERE position = 1",
            "UPDATE slot SET label = replace(hex(zeroblob(257)), '00', 'é') WHERE position = 1",
            "UPDATE slot SET label = cast(x'ff' AS TEXT) WHERE position = 1",
            "UPDATE slot SET bottle_id = zeroblob(16) WHERE position = 2",
            "UPDATE slot SET bottle_id = unhex(printf('%032x', 3)) WHERE position = 2",
            "UPDATE slot SET bottle_id = x'01' WHERE position = 2",
            "UPDATE slot SET bottle_id = '1234567890123456' WHERE position = 2",
            "UPDATE slot SET bottle_id = zeroblob(1048576) WHERE position = 2",
            "UPDATE bottle SET archive_at = 0 WHERE id = zeroblob(16)",
            "UPDATE bottle SET archive_at = '' WHERE id = zeroblob(16)",
        ] {
            let mut tx = db.begin().await.unwrap();
            sqlx::query(mutation).execute(&mut *tx).await.unwrap();
            assert_invalid(&mut tx, mutation).await;
            tx.rollback().await.unwrap();
        }
    }

    #[tokio::test]
    async fn accepts_upper_bounds_but_rejects_extra_rows() {
        let mut db = database().await;
        sqlx::raw_sql(
            "INSERT INTO collectible_set (id, name, slot_count)
                 VALUES (zeroblob(16), replace(hex(zeroblob(256)), '00', 'é'), 128);
             WITH RECURSIVE positions(n) AS (VALUES(128) UNION ALL SELECT n - 1 FROM positions WHERE n > 1)
             INSERT INTO slot
                 SELECT zeroblob(16), n, replace(hex(zeroblob(256)), '00', 'é'), NULL FROM positions;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let set = load(&mut db).await.unwrap().unwrap();
        assert_eq!(set.slot_count, 128);
        assert_eq!(set.name.len(), 512);
        assert_eq!(set.slots.len(), 128);
        assert_eq!(set.active_count, 0);
        for (index, slot) in set.slots.iter().enumerate() {
            assert_eq!(slot.position, index + 1);
            assert_eq!(slot.label.len(), 512);
        }
        sqlx::query("INSERT INTO slot VALUES (?, 129, 'Extra', NULL)")
            .bind(ID)
            .execute(&mut db)
            .await
            .unwrap();
        assert_invalid(&mut db, "lookahead row").await;
    }

    async fn assert_invalid(db: &mut SqliteConnection, context: &str) {
        assert!(
            matches!(read(db, ID).await, Err(sqlx::Error::Protocol(message)) if message == "invalid stored collectible set"),
            "accepted {context}"
        );
    }
}
