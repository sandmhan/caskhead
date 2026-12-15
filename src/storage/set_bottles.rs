//! Private inventory labels for collectible sets; authorization belongs to the caller.

use crate::domain::valid_text;
use sqlx::{QueryBuilder, Row, SqliteConnection, sqlite::SqliteRow};

/// Visible choices per page, excluding one lookahead row.
pub(crate) const PAGE_SIZE: usize = 20;
const MAX_SLOTS: i64 = 128;
const LABEL_BYTES: usize = 512;
const TIMESTAMP_BYTES: usize = 64;

/// Current label and both revisions for one physical purchase. Acquisition
/// details, release notes and archive timestamps are not projected.
pub(crate) struct BottleLabel {
    pub id: [u8; 16],
    pub bottle_revision: i64,
    pub release_revision: i64,
    pub name: String,
    pub location: Option<String>,
    /// Physical bottle archive state, independent of release retirement.
    pub archived: bool,
}

/// Current inventory label for an occupied, one-based set slot.
pub(crate) struct LinkedLabel {
    pub position: u16,
    pub bottle: BottleLabel,
}

// Bound text and BLOBs before SQLx materializes them. Invalid sentinels must
// not hide a damaged row as a missing location or an empty slot.
const BOTTLE_FIELDS: &str = "
    CASE WHEN typeof(b.id) = 'blob' AND octet_length(b.id) = 16 THEN b.id END AS id,
    CASE WHEN typeof(b.revision) = 'integer' THEN b.revision ELSE 0 END AS bottle_revision,
    CASE WHEN typeof(r.id) = 'blob' AND octet_length(r.id) = 16 AND typeof(r.revision) = 'integer'
         THEN r.revision ELSE 0 END AS release_revision,
    CASE WHEN typeof(r.name) = 'text' AND octet_length(r.name) <= 512
         THEN r.name ELSE '' END AS name,
    CASE WHEN b.location IS NULL OR (typeof(b.location) = 'text' AND octet_length(b.location) <= 512)
         THEN b.location ELSE '' END AS location,
    CASE WHEN b.archive_at IS NULL THEN NULL
         WHEN typeof(b.archive_at) = 'text' AND octet_length(b.archive_at) <= 64
         THEN b.archive_at ELSE '' END AS archive_at";

const CHOICES_FROM: &str = "
    FROM bottle AS b
    LEFT JOIN release AS r ON r.id = b.release_id
    WHERE EXISTS (SELECT 1 FROM collectible_set WHERE id = ?1)
      AND b.archive_at IS NULL
      AND NOT EXISTS (SELECT 1 FROM slot AS s WHERE s.set_id = ?1 AND s.bottle_id = b.id)
    ORDER BY r.name COLLATE NOCASE, b.id
    LIMIT ?2 OFFSET ?3";

// Left joins keep a broken bottle/release reference visible to validation.
const LINKED_FROM: &str = "
    FROM slot AS s
    JOIN collectible_set AS c ON c.id = s.set_id
    LEFT JOIN bottle AS b ON b.id = s.bottle_id
    LEFT JOIN release AS r ON r.id = b.release_id
    WHERE s.set_id = ?1 AND s.bottle_id IS NOT NULL
    ORDER BY s.position
    LIMIT ?2";

/// Read a one-based page of unarchived purchases not linked in this set,
/// ordered by case-insensitive release name then physical bottle ID. Includes
/// finished purchases and releases that have been retired. Returns at most
/// 20 rows plus one validated lookahead; the caller trims it before rendering.
/// A missing set or a page past the end returns no rows. Pages can shift after
/// writes between reads. The caller must authorize the owner.
pub(crate) async fn choices(
    db: &mut SqliteConnection,
    set_id: [u8; 16],
    page: u32,
) -> sqlx::Result<Vec<BottleLabel>> {
    let skipped = page
        .checked_sub(1)
        .ok_or_else(|| sqlx::Error::InvalidArgument("set bottle page must start at 1".into()))?;
    let mut sql = QueryBuilder::new("SELECT ");
    let rows = sql
        .push(BOTTLE_FIELDS)
        .push(CHOICES_FROM)
        .build()
        .bind(set_id)
        .bind((PAGE_SIZE + 1) as i64)
        .bind(i64::from(skipped) * PAGE_SIZE as i64)
        .fetch_all(db)
        .await?;
    rows.iter().map(decode).collect()
}

/// Read the labels of occupied slots in position order, including archived
/// purchases. Empty slots and missing sets yield no labels. May be called on
/// a transaction connection to share the snapshot with the set's other fields.
/// The caller must authorize the owner.
pub(crate) async fn linked_labels(
    db: &mut SqliteConnection,
    set_id: [u8; 16],
) -> sqlx::Result<Vec<LinkedLabel>> {
    let mut sql = QueryBuilder::new(
        "SELECT CASE WHEN typeof(s.position) = 'integer' THEN s.position ELSE 0 END AS position,",
    );
    let rows = sql
        .push(BOTTLE_FIELDS)
        .push(LINKED_FROM)
        .build()
        .bind(set_id)
        .bind(MAX_SLOTS + 1)
        .fetch_all(db)
        .await?;
    if rows.len() > MAX_SLOTS as usize {
        return Err(invalid_row());
    }
    let mut previous = 0;
    rows.iter()
        .map(|row| {
            let position: i64 = row.try_get("position").map_err(|_| invalid_row())?;
            if position <= previous || position > MAX_SLOTS {
                return Err(invalid_row());
            }
            previous = position;
            Ok(LinkedLabel {
                position: position as u16,
                bottle: decode(row)?,
            })
        })
        .collect()
}

fn decode(row: &SqliteRow) -> sqlx::Result<BottleLabel> {
    let redact = |_| invalid_row();
    let id: Option<[u8; 16]> = row.try_get("id").map_err(redact)?;
    let archive: Option<String> = row.try_get("archive_at").map_err(redact)?;
    if archive
        .as_deref()
        .is_some_and(|value| !valid_text(value, TIMESTAMP_BYTES))
    {
        return Err(invalid_row());
    }
    let label = BottleLabel {
        id: id.ok_or_else(invalid_row)?,
        bottle_revision: row.try_get("bottle_revision").map_err(redact)?,
        release_revision: row.try_get("release_revision").map_err(redact)?,
        name: row.try_get("name").map_err(redact)?,
        location: row.try_get("location").map_err(redact)?,
        archived: archive.is_some(),
    };
    if label.bottle_revision <= 0
        || label.release_revision <= 0
        || !valid_text(&label.name, LABEL_BYTES)
        || label
            .location
            .as_deref()
            .is_some_and(|s| !valid_text(s, LABEL_BYTES))
    {
        return Err(invalid_row());
    }
    Ok(label)
}

fn invalid_row() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored set bottle label".into())
}

#[cfg(test)]
mod tests {
    use super::{choices, linked_labels};
    use crate::storage::MIGRATIONS;
    use sqlx::{Connection, SqliteConnection};

    const MAIN: [u8; 16] = [1; 16];
    const OTHER: [u8; 16] = [2; 16];
    const MISSING: [u8; 16] = [3; 16];

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for &migration in MIGRATIONS {
            sqlx::raw_sql(migration).execute(&mut db).await.unwrap();
        }
        // Deliberately malformed UTF-8 in private notes: the picker should
        // never load full release details or purchase information.
        sqlx::raw_sql(
            "INSERT INTO release (id, name, revision, archive_at, notes) VALUES
                 (unhex(printf('%032x', 1)), 'house', 11, NULL, CAST(X'FF' AS TEXT)),
                 (unhex(printf('%032x', 2)), 'Zebra', 23, NULL, CAST(X'FF' AS TEXT)),
                 (unhex(printf('%032x', 3)), 'Aardvark', 9007199254740993, '2025-01-01', CAST(X'FF' AS TEXT));
             WITH RECURSIVE ids(n) AS (VALUES (25) UNION ALL SELECT n-1 FROM ids WHERE n > 1)
             INSERT INTO bottle (id, release_id, cost_minor, currency, capacity_ml, remaining_ml,
                                 status, location, archive_at, revision)
             SELECT unhex(printf('%032x', n)), unhex(printf('%032x', CASE n WHEN 25 THEN 3 WHEN 1 THEN 2 ELSE 1 END)),
                    17634, 'EUR', 700, CASE WHEN n = 3 THEN 0 ELSE 700 END,
                    CASE WHEN n = 3 THEN 'finished' ELSE 'sealed' END,
                    CASE WHEN n = 25 THEN NULL ELSE printf('Shelf %d', n) END,
                    CASE WHEN n = 2 THEN '2025-02-01' ELSE NULL END, n + 10
             FROM ids;
             INSERT INTO collectible_set (id, name, slot_count) VALUES
                 (unhex('01010101010101010101010101010101'), 'Main', 3),
                 (unhex('02020202020202020202020202020202'), 'Other', 2);
             INSERT INTO slot (set_id, position, label, bottle_id) VALUES
                 (unhex('01010101010101010101010101010101'), 3, 'Batch', unhex(printf('%032x', 2))),
                 (unhex('01010101010101010101010101010101'), 2, 'Open', NULL),
                 (unhex('01010101010101010101010101010101'), 1, 'Batch', unhex(printf('%032x', 4))),
                 (unhex('02020202020202020202020202020202'), 2, 'Batch', unhex(printf('%032x', 4))),
                 (unhex('02020202020202020202020202020202'), 1, 'Batch', unhex(printf('%032x', 5)));",
        )
        .execute(&mut db)
        .await
        .unwrap();
        db
    }

    #[tokio::test]
    async fn choices_page_by_release_then_physical_id_with_one_lookahead() {
        let mut db = database().await;
        let first = choices(&mut db, MAIN, 1).await.unwrap();
        let second = choices(&mut db, MAIN, 2).await.unwrap();
        let ids = |rows: &[super::BottleLabel]| {
            rows.iter()
                .map(|row| u128::from_be_bytes(row.id))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(&first),
            [25, 3].into_iter().chain(5..=23).collect::<Vec<_>>()
        );
        assert_eq!(ids(&second), [23, 24, 1]);
        assert_eq!(first[0].name, "Aardvark"); // A retired release is eligible.
        assert_eq!(first[0].release_revision, 9007199254740993);
        assert_eq!(first[0].location, None);
        assert_eq!(first[1].name, "house"); // A finished bottle is eligible.
        assert_eq!(first[1].location.as_deref(), Some("Shelf 3"));
        assert_eq!(first[2].name, "house"); // Another purchase on the same release.
        assert_eq!(first[2].location.as_deref(), Some("Shelf 5"));
        assert_eq!(
            (first[1].bottle_revision, first[2].bottle_revision),
            (13, 15)
        );
        assert_eq!(
            (first[1].release_revision, first[2].release_revision),
            (11, 11)
        );
        assert!(first.iter().chain(&second).all(|row| !row.archived));
        assert!(choices(&mut db, MAIN, 3).await.unwrap().is_empty());
        assert!(choices(&mut db, MAIN, u32::MAX).await.unwrap().is_empty());
        assert!(choices(&mut db, MISSING, 1).await.unwrap().is_empty());
        assert!(matches!(
            choices(&mut db, MAIN, 0).await,
            Err(sqlx::Error::InvalidArgument(_))
        ));

        let other = ids(&choices(&mut db, OTHER, 1).await.unwrap());
        assert!(!other.contains(&5));
        assert!(ids(&first).contains(&5)); // Membership in another set doesn't exclude it here.
    }

    #[tokio::test]
    async fn linked_labels_are_private_to_the_set_and_keep_archived_purchases_in_slot_order() {
        let mut db = database().await;
        let main = linked_labels(&mut db, MAIN).await.unwrap();
        let other = linked_labels(&mut db, OTHER).await.unwrap();
        let keys = |rows: &[super::LinkedLabel]| {
            rows.iter()
                .map(|row| (row.position, u128::from_be_bytes(row.bottle.id)))
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(&main), [(1, 4), (3, 2)]);
        assert_eq!(keys(&other), [(1, 5), (2, 4)]); // Same physical target in both sets.
        assert!(linked_labels(&mut db, MISSING).await.unwrap().is_empty());
        assert!(!main[0].bottle.archived);
        assert!(main[1].bottle.archived);
        assert_eq!(main[1].bottle.name, "house");
        assert_eq!(main[1].bottle.location.as_deref(), Some("Shelf 2"));
        assert_eq!(
            (
                main[1].bottle.bottle_revision,
                main[1].bottle.release_revision
            ),
            (12, 11)
        );
    }

    #[tokio::test]
    async fn linked_reader_accepts_all_128_slots_and_rejects_an_out_of_range_row() {
        let mut db = database().await;
        sqlx::raw_sql(
            "INSERT INTO collectible_set (id, name, slot_count) VALUES (zeroblob(16), 'Full', 128);
             WITH RECURSIVE positions(n) AS (VALUES (128) UNION ALL SELECT n-1 FROM positions WHERE n > 0)
             INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
             SELECT unhex(printf('%032x', 100 + n)), unhex(printf('%032x', 1)), 700, 700, 'sealed' FROM positions;
             INSERT INTO slot (set_id, position, label, bottle_id)
             SELECT zeroblob(16), id - 100, 'Batch', unhex(printf('%032x', id))
             FROM (WITH RECURSIVE ids(id) AS (VALUES (228) UNION ALL SELECT id-1 FROM ids WHERE id > 100 + 1)
                   SELECT id FROM ids);",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let labels = linked_labels(&mut db, [0; 16]).await.unwrap();
        assert_eq!(labels.len(), 128);
        assert!(
            labels
                .iter()
                .zip(1_u16..=128)
                .all(|(row, position)| row.position == position
                    && u128::from_be_bytes(row.bottle.id) == 100 + u128::from(position))
        );
        sqlx::raw_sql(
            "PRAGMA ignore_check_constraints = ON;
             INSERT INTO slot (set_id, position, label, bottle_id)
             VALUES (zeroblob(16), 129, 'Bad', unhex(printf('%032x', 1)));",
        )
        .execute(&mut db)
        .await
        .unwrap();
        assert!(linked_labels(&mut db, [0; 16]).await.is_err());
    }

    #[tokio::test]
    async fn validates_text_in_bytes_and_rejects_malformed_lookahead_without_leaking_text() {
        let mut db = database().await;
        let exact = "é".repeat(256);
        sqlx::query("UPDATE bottle SET location = ?, revision = revision + 1 WHERE id = ?")
            .bind(&exact)
            .bind(23_u128.to_be_bytes())
            .execute(&mut db)
            .await
            .unwrap();
        assert_eq!(
            choices(&mut db, MAIN, 1).await.unwrap()[20]
                .location
                .as_deref(),
            Some(exact.as_str())
        );
        for invalid in ["é".repeat(257), "\t\n".into(), "Private\0Location".into()] {
            sqlx::query("UPDATE bottle SET location = ?, revision = revision + 1 WHERE id = ?")
                .bind(invalid)
                .bind(23_u128.to_be_bytes())
                .execute(&mut db)
                .await
                .unwrap();
            assert!(matches!(choices(&mut db, MAIN, 1).await,
                Err(sqlx::Error::Protocol(message)) if message == "invalid stored set bottle label"));
        }
        sqlx::query(
            "UPDATE release SET name = CAST(X'FF' AS TEXT), revision = revision + 1 WHERE id = ?",
        )
        .bind(1_u128.to_be_bytes())
        .execute(&mut db)
        .await
        .unwrap();
        assert!(matches!(linked_labels(&mut db, MAIN).await,
            Err(sqlx::Error::Protocol(message)) if message == "invalid stored set bottle label"));
    }

    #[tokio::test]
    async fn rejects_corrupt_archive_state_for_linked_bottles() {
        let mut db = database().await;
        for value in [b"  ".as_slice(), b"private\0", b"\xff", &[b'x'; 66]] {
            let mut tx = db.begin().await.unwrap();
            sqlx::query(
                "UPDATE bottle SET archive_at = CAST(? AS TEXT), revision = revision + 1 WHERE archive_at IS NOT NULL"
            )
            .bind(value)
            .execute(&mut *tx)
            .await
            .unwrap();
            assert!(matches!(linked_labels(&mut tx, MAIN).await,
                Err(sqlx::Error::Protocol(message)) if message == "invalid stored set bottle label"));
            tx.rollback().await.unwrap();
        }
    }

    #[tokio::test]
    async fn rejects_dangling_links_invalid_ids_and_nonpositive_revisions() {
        let mut db = database().await;
        sqlx::raw_sql("PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON;")
            .execute(&mut db)
            .await
            .unwrap();
        for sql in [
            "UPDATE slot SET bottle_id = zeroblob(16) WHERE position = 1",
            "UPDATE slot SET bottle_id = zeroblob(1024) WHERE position = 1",
            "UPDATE bottle SET release_id = zeroblob(16), revision = revision + 1 WHERE id = unhex(printf('%032x', 4))",
            "INSERT INTO release (id, name) VALUES (zeroblob(15), 'Malformed ID');
             UPDATE bottle SET release_id = zeroblob(15), revision = revision + 1 WHERE id = unhex(printf('%032x', 4))",
            "INSERT INTO release (id, name, revision) VALUES (zeroblob(16), 'Malformed release revision', 0);
             UPDATE bottle SET release_id = zeroblob(16), revision = revision + 1 WHERE id = unhex(printf('%032x', 4))",
            "INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, revision)
             VALUES (zeroblob(16), unhex(printf('%032x', 1)), 700, 700, 'sealed', 0);
             UPDATE slot SET bottle_id = zeroblob(16) WHERE position = 1",
        ] {
            let mut tx = db.begin().await.unwrap();
            sqlx::raw_sql(sql).execute(&mut *tx).await.unwrap();
            assert!(linked_labels(&mut tx, MAIN).await.is_err(), "{sql}");
            tx.rollback().await.unwrap();
        }
        sqlx::query(
            "INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
                     VALUES (zeroblob(15), unhex(printf('%032x', 3)), 700, 700, 'sealed')",
        )
        .execute(&mut db)
        .await
        .unwrap();
        assert!(choices(&mut db, MAIN, 1).await.is_err());
    }
}
