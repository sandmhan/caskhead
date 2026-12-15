//! Bounded collectible-set summaries for the authorized desktop caller.

use std::collections::HashSet;

use crate::domain::valid_text;
use sqlx::SqliteConnection;

/// The reader may return one extra header to indicate a next page.
pub(crate) const PAGE_SIZE: usize = 20;
const MAX_SLOTS: usize = 128;
const LABEL_BYTES: usize = 512;
const TIMESTAMP_BYTES: usize = 64;
const MAX_ROWS: usize = (PAGE_SIZE + 1) * MAX_SLOTS;

// Page by headers before joining slots, including a header with no slots so
// the reader rejects rather than silently skips it. Bound all text and IDs
// before SQLx decodes them. Distinguish empty slots from malformed or
// missing links, and validate the same archive state as the set detail read.
const SELECT: &str = "
    WITH page AS MATERIALIZED (
        SELECT id, name, slot_count, revision, created_at
        FROM collectible_set
        ORDER BY created_at DESC, id DESC
        LIMIT ?1 OFFSET ?2
    )
    SELECT CASE WHEN typeof(p.id) = 'blob' AND octet_length(p.id) = 16 THEN p.id END,
           CASE WHEN typeof(p.name) = 'text' AND octet_length(p.name) <= ?3
                THEN p.name ELSE '' END,
           CASE WHEN typeof(p.slot_count) = 'integer' THEN p.slot_count ELSE 0 END,
           CASE WHEN typeof(p.revision) = 'integer' THEN p.revision ELSE 0 END,
           CASE WHEN typeof(p.created_at) = 'text' AND octet_length(p.created_at) <= ?4
                THEN p.created_at ELSE '' END,
           CASE WHEN typeof(s.position) = 'integer' THEN s.position ELSE 0 END,
           CASE WHEN typeof(s.label) = 'text' AND octet_length(s.label) <= ?3
                THEN s.label ELSE '' END,
           b.id,
           CASE WHEN b.archive_at IS NULL THEN NULL
                WHEN typeof(b.archive_at) = 'text' AND octet_length(b.archive_at) <= ?4
                THEN b.archive_at ELSE '' END,
           s.bottle_id IS NULL
    FROM page AS p
    LEFT JOIN slot AS s ON s.set_id = p.id
    LEFT JOIN bottle AS b ON b.id = CASE WHEN typeof(s.bottle_id) = 'blob'
                                        AND octet_length(s.bottle_id) = 16 THEN s.bottle_id END
    ORDER BY p.created_at DESC, p.id DESC, s.position
    LIMIT ?5";

type SlotRow = (
    Option<[u8; 16]>,
    String,
    i64,
    i64,
    String,
    i64,
    String,
    Option<[u8; 16]>,
    Option<String>,
    bool,
);

/// Owner-only summary. Neither slot labels nor linked bottle IDs are returned.
#[derive(Debug)]
pub(crate) struct SetHeader {
    pub id: [u8; 16],
    pub name: String,
    pub slot_count: u8,
    /// Distinct bottles that are not archived, irrespective of their status or release.
    pub active_count: u8,
}

/// Read a one-based page by descending creation time and ID. Validates even the
/// lookahead header and its slots; the caller hides that row. Pages may move
/// after writes between reads. The caller is responsible for authorization.
pub(crate) async fn headers(db: &mut SqliteConnection, page: u32) -> sqlx::Result<Vec<SetHeader>> {
    let skipped = page
        .checked_sub(1)
        .ok_or_else(|| sqlx::Error::InvalidArgument("set page must start at 1".into()))?;
    let rows = sqlx::query_as::<_, SlotRow>(SELECT)
        .bind((PAGE_SIZE + 1) as i64)
        .bind(i64::from(skipped) * PAGE_SIZE as i64)
        .bind(LABEL_BYTES as i64)
        .bind(TIMESTAMP_BYTES as i64)
        .bind((MAX_ROWS + 1) as i64)
        .fetch_all(db)
        .await
        .map_err(|error| match error {
            sqlx::Error::ColumnDecode { .. } => invalid_row(),
            other => other,
        })?;

    // A valid page could never fill the extra joined row. Fail on overflow
    // instead of trying to validate a potentially truncated set.
    if rows.len() > MAX_ROWS {
        return Err(invalid_row());
    }
    rows.chunk_by(|a, b| a.0 == b.0).map(header).collect()
}

fn header(slots: &[SlotRow]) -> sqlx::Result<SetHeader> {
    let (id, name, declared, revision, created_at, ..) = slots.first().ok_or_else(invalid_row)?;
    if slots.len() > MAX_SLOTS
        || *declared != slots.len() as i64
        || *revision < 1
        || !valid_text(name, LABEL_BYTES)
        || !valid_text(created_at, TIMESTAMP_BYTES)
    {
        return Err(invalid_row());
    }
    let id = id.ok_or_else(invalid_row)?;
    let mut linked = HashSet::new();
    let mut active_count = 0;
    for (index, (_, _, _, _, _, position, label, bottle, archive, empty)) in
        slots.iter().enumerate()
    {
        if *position != (index + 1) as i64 || !valid_text(label, LABEL_BYTES) {
            return Err(invalid_row());
        }
        match (*empty, bottle, archive.as_deref()) {
            (true, None, None) => (),
            (false, Some(id), archive)
                if linked.insert(*id)
                    && archive.is_none_or(|value| valid_text(value, TIMESTAMP_BYTES)) =>
            {
                active_count += u8::from(archive.is_none());
            }
            _ => return Err(invalid_row()),
        }
    }
    Ok(SetHeader {
        id,
        name: name.clone(),
        slot_count: slots.len() as u8,
        active_count,
    })
}

fn invalid_row() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored collectible set".into())
}

#[cfg(test)]
mod tests {
    use super::{SetHeader, headers};
    use sqlx::{Connection, SqliteConnection};

    const SCHEMA: &str = "
        CREATE TABLE release (id BLOB PRIMARY KEY, archive_at TEXT) STRICT;
        CREATE TABLE bottle (
            id BLOB PRIMARY KEY, release_id BLOB REFERENCES release(id),
            status TEXT, archive_at TEXT
        ) STRICT;
        CREATE TABLE collectible_set (
            id BLOB PRIMARY KEY CHECK(length(id) = 16), name TEXT NOT NULL,
            slot_count INTEGER NOT NULL CHECK(slot_count BETWEEN 1 AND 128),
            revision INTEGER NOT NULL DEFAULT 1 CHECK(revision > 0),
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        ) STRICT;
        CREATE INDEX set_creation ON collectible_set (created_at DESC, id DESC);
        CREATE TABLE slot (
            set_id BLOB NOT NULL REFERENCES collectible_set(id),
            position INTEGER NOT NULL CHECK(position BETWEEN 1 AND 128),
            label TEXT NOT NULL,
            bottle_id BLOB REFERENCES bottle(id) CHECK(length(bottle_id) = 16),
            PRIMARY KEY (set_id, position), UNIQUE (set_id, bottle_id)
        ) STRICT;";

    // Permit rows that the actual STRICT types, keys or checks would prevent.
    const CORRUPT_SCHEMA: &str = "
        CREATE TABLE collectible_set (id ANY, name ANY, slot_count ANY, revision ANY,
                                      created_at ANY DEFAULT CURRENT_TIMESTAMP) STRICT;
        CREATE TABLE slot (set_id ANY, position ANY, label ANY, bottle_id ANY) STRICT;
        CREATE INDEX slot_set ON slot (set_id);
        CREATE TABLE bottle (id BLOB PRIMARY KEY, archive_at TEXT) STRICT;
        INSERT INTO collectible_set (id, name, slot_count, revision)
        VALUES (zeroblob(16), 'Shelf', 3, 1);
        INSERT INTO bottle VALUES (unhex(printf('%032x', 1)), NULL),
                                  (unhex(printf('%032x', 2)), CURRENT_TIMESTAMP);
        INSERT INTO slot VALUES (zeroblob(16), 1, 'Slot', unhex(printf('%032x', 1))),
                                (zeroblob(16), 2, 'Slot', unhex(printf('%032x', 2))),
                                (zeroblob(16), 3, 'Empty', NULL);";

    const COLLECTION: &str = "
        INSERT INTO release VALUES (zeroblob(16), '2025-01-01 00:00:00');
        INSERT INTO bottle VALUES
            (unhex(printf('%032x', 10)), zeroblob(16), 'finished', NULL),
            (unhex(printf('%032x', 11)), zeroblob(16), 'sealed', NULL),
            (unhex(printf('%032x', 12)), zeroblob(16), 'opened', '2025-01-01 00:00:00');
        INSERT INTO collectible_set (id, name, slot_count) VALUES
            (zeroblob(16), replace(hex(zeroblob(256)), '00', 'é'), 5),
            (unhex(printf('%032x', 1)), 'Empty set', 1),
            (unhex(printf('%032x', 2)), 'Another set', 1);
        INSERT INTO slot VALUES
            (zeroblob(16), 4, 'Same', NULL),
            (zeroblob(16), 5, 'Same', NULL),
            (zeroblob(16), 2, 'Same', unhex(printf('%032x', 11))),
            (zeroblob(16), 3, 'Same', unhex(printf('%032x', 12))),
            (zeroblob(16), 1, replace(hex(zeroblob(256)), '00', 'é'), unhex(printf('%032x', 10))),
            (unhex(printf('%032x', 1)), 1, 'Slot', NULL),
            (unhex(printf('%032x', 2)), 1, 'Slot', unhex(printf('%032x', 10)));";

    const MANY: &str = "
        WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n + 1 FROM ids WHERE n < 41)
        INSERT INTO collectible_set (id, name, slot_count, created_at)
        SELECT unhex(printf('%032x', n)), printf('Set %d', n), 1,
               CASE WHEN n = 1 THEN '2025-01-02 00:00:00' ELSE '2025-01-01 00:00:00' END
        FROM ids;
        INSERT INTO slot (set_id, position, label) SELECT id, 1, 'Slot' FROM collectible_set;";

    async fn database(schema: &'static str) -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(schema).execute(&mut db).await.unwrap();
        db
    }

    #[tokio::test]
    async fn counts_physical_links_and_tracks_archive_and_restore_without_removing_links() {
        let mut db = database(SCHEMA).await;
        sqlx::raw_sql(COLLECTION).execute(&mut db).await.unwrap();
        for (archive, expected) in [
            (None, (2, 1)),
            (Some("2025-01-03 00:00:00"), (1, 0)),
            (None, (2, 1)),
        ] {
            sqlx::query("UPDATE bottle SET archive_at = ? WHERE id = unhex(printf('%032x', 10))")
                .bind(archive)
                .execute(&mut db)
                .await
                .unwrap();
            let rows = headers(&mut db, 1).await.unwrap();
            assert_eq!(rows.len(), 3);
            let find = |id: u128| rows.iter().find(|row| row.id == id.to_be_bytes()).unwrap();
            let shelf = find(0);
            assert_eq!((shelf.slot_count, shelf.active_count), (5, expected.0));
            assert_eq!(shelf.name, "é".repeat(256));
            assert_eq!(find(1).active_count, 0);
            assert_eq!(find(2).active_count, expected.1);
        }
    }

    #[tokio::test]
    async fn orders_by_creation_then_id_with_twenty_and_one_lookahead() {
        let mut db = database(SCHEMA).await;
        assert!(headers(&mut db, 1).await.unwrap().is_empty());
        sqlx::raw_sql(MANY).execute(&mut db).await.unwrap();
        let keys = |rows: &[SetHeader]| {
            rows.iter()
                .map(|row| u128::from_be_bytes(row.id))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            keys(&headers(&mut db, 1).await.unwrap()),
            std::iter::once(1)
                .chain((22..=41).rev())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            keys(&headers(&mut db, 2).await.unwrap()),
            (2..=22).rev().collect::<Vec<_>>()
        );
        assert_eq!(keys(&headers(&mut db, 3).await.unwrap()), [2]);
        assert!(headers(&mut db, 4).await.unwrap().is_empty());
        assert!(headers(&mut db, u32::MAX).await.unwrap().is_empty());
        assert!(matches!(
            headers(&mut db, 0).await,
            Err(sqlx::Error::InvalidArgument(_))
        ));

        // ID 21 is not on page one, but ID 22 is its lookahead.
        for (id, accepted) in [(21_u128, true), (22, false)] {
            sqlx::query("UPDATE slot SET label = char(8195) WHERE set_id = ?")
                .bind(id.to_be_bytes())
                .execute(&mut db)
                .await
                .unwrap();
            assert_eq!(headers(&mut db, 1).await.is_ok(), accepted);
        }
    }

    #[tokio::test]
    async fn full_page_with_full_sets_rejects_overflow_instead_of_truncating() {
        let mut db = database(CORRUPT_SCHEMA).await;
        sqlx::raw_sql(
            "DELETE FROM collectible_set;
             DELETE FROM slot;
             WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n + 1 FROM ids WHERE n < 21)
             INSERT INTO collectible_set (id, name, slot_count, revision)
             SELECT unhex(printf('%032x', n)), 'Set', 128, 1 FROM ids;
             WITH RECURSIVE positions(n) AS (VALUES(1) UNION ALL SELECT n + 1 FROM positions WHERE n < 128)
             INSERT INTO slot SELECT id, n, 'Slot', NULL FROM collectible_set CROSS JOIN positions;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let rows = headers(&mut db, 1).await.unwrap();
        assert_eq!(rows.len(), 21);
        assert!(
            rows.iter()
                .all(|row| row.slot_count == 128 && row.active_count == 0)
        );
        // This sorts last, after a full, otherwise valid joined page.
        sqlx::query("INSERT INTO slot VALUES (unhex(printf('%032x', 1)), 129, 'Extra', NULL)")
            .execute(&mut db)
            .await
            .unwrap();
        assert!(headers(&mut db, 1).await.is_err());
    }

    #[tokio::test]
    async fn accepts_full_slot_count_and_rejects_incomplete_or_corrupt_rows() {
        let mut db = database(CORRUPT_SCHEMA).await;
        assert_eq!(headers(&mut db, 1).await.unwrap()[0].active_count, 1);
        {
            let mut tx = db.begin().await.unwrap();
            sqlx::raw_sql(
                "UPDATE collectible_set SET slot_count = 128, revision = 9223372036854775807;
                 WITH RECURSIVE positions(n) AS (VALUES(4) UNION ALL SELECT n + 1 FROM positions WHERE n < 128)
                 INSERT INTO slot SELECT zeroblob(16), n, 'Empty', NULL FROM positions;",
            )
            .execute(&mut *tx)
            .await
            .unwrap();
            assert_eq!(headers(&mut tx, 1).await.unwrap()[0].slot_count, 128);
            tx.rollback().await.unwrap();
        }
        for sql in [
            "UPDATE collectible_set SET id = zeroblob(1048576)",
            "UPDATE collectible_set SET name = 'Shelf' || char(0) || 'Hidden'",
            "UPDATE collectible_set SET name = replace(hex(zeroblob(257)), '00', 'é')",
            "UPDATE collectible_set SET name = CAST(x'ff' AS TEXT)",
            "UPDATE collectible_set SET slot_count = 2",
            "UPDATE collectible_set SET slot_count = 4",
            "UPDATE collectible_set SET slot_count = '3'",
            "UPDATE collectible_set SET slot_count = 0",
            "UPDATE collectible_set SET slot_count = 129",
            "UPDATE collectible_set SET revision = -1",
            "UPDATE collectible_set SET created_at = NULL",
            "DELETE FROM slot",
            "UPDATE slot SET position = 0 WHERE position = 1",
            "UPDATE slot SET position = 2 WHERE position = 1",
            "UPDATE slot SET position = 129 WHERE position = 1",
            "UPDATE slot SET position = '1' WHERE position = 1",
            "UPDATE slot SET label = char(8195) WHERE position = 2",
            "UPDATE slot SET label = 'Slot' || char(0) || 'Hidden' WHERE position = 2",
            "UPDATE slot SET label = replace(hex(zeroblob(257)), '00', 'é') WHERE position = 2",
            "UPDATE slot SET label = CAST(x'ff' AS TEXT) WHERE position = 2",
            "UPDATE slot SET label = zeroblob(16) WHERE position = 2",
            "UPDATE slot SET label = NULL WHERE position = 2",
            "UPDATE slot SET bottle_id = zeroblob(16) WHERE position = 2",
            "UPDATE slot SET bottle_id = zeroblob(1048576) WHERE position = 2",
            "UPDATE slot SET bottle_id = '0123456789abcdef' WHERE position = 2",
            "UPDATE slot SET bottle_id = unhex(printf('%032x', 1)) WHERE position = 2",
            "UPDATE slot SET bottle_id = unhex(printf('%032x', 2)) WHERE position = 3",
            "UPDATE bottle SET archive_at = '  ' WHERE archive_at IS NOT NULL",
            "UPDATE bottle SET archive_at = 'private' || char(0) WHERE archive_at IS NOT NULL",
            "UPDATE bottle SET archive_at = CAST(x'ff' AS TEXT) WHERE archive_at IS NOT NULL",
            "UPDATE bottle SET archive_at = hex(zeroblob(33)) WHERE archive_at IS NOT NULL",
        ] {
            let mut tx = db.begin().await.unwrap();
            sqlx::query(sql).execute(&mut *tx).await.unwrap();
            assert!(headers(&mut tx, 1).await.is_err(), "{sql}");
            tx.rollback().await.unwrap();
        }
    }
}
