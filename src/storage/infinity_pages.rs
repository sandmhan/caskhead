//! Bounded, private desktop reads of infinity containers and ledger snapshots.

use crate::domain::valid_text;
use sqlx::SqliteConnection;

/// Maximum number of visible rows; both readers may return one extra row.
pub(crate) const PAGE_SIZE: usize = 20;
const LABEL_BYTES: usize = 512;
const TIMESTAMP_BYTES: usize = 64;

// Check storage classes and bound text and BLOBs before SQLx materializes
// them. Invalid sentinels must never turn malformed sources into withdrawals.
const CONTAINERS: &str = "
    SELECT CASE WHEN typeof(c.id) = 'blob' AND octet_length(c.id) = 16 THEN c.id END,
           CASE WHEN typeof(c.name) = 'text' AND octet_length(c.name) <= ? THEN c.name ELSE '' END,
           CASE WHEN typeof(c.capacity_ml) = 'integer' THEN c.capacity_ml ELSE 0 END,
           CASE WHEN typeof(c.created_at) = 'text' AND octet_length(c.created_at) <= ?
                THEN c.created_at ELSE '' END
    FROM infinity AS c
    ORDER BY c.created_at DESC, c.id DESC
    LIMIT ? OFFSET ?";

const ENTRIES: &str = "
    SELECT CASE WHEN typeof(e.position) = 'integer' THEN e.position ELSE -1 END,
           CASE WHEN typeof(e.volume_ml) = 'integer' THEN e.volume_ml ELSE 0 END,
           CASE WHEN e.bottle_id IS NULL THEN 0
                WHEN typeof(e.bottle_id) = 'blob' AND octet_length(e.bottle_id) = 16 THEN 1 END,
           CASE WHEN e.source_name IS NULL OR (typeof(e.source_name) = 'text'
                AND octet_length(e.source_name) <= ?) THEN e.source_name ELSE '' END,
           CASE typeof(e.abv_bp) WHEN 'null' THEN NULL WHEN 'integer' THEN e.abv_bp ELSE -1 END
    FROM infinity_entry AS e
    WHERE e.infinity_id = ?
    ORDER BY e.position DESC
    LIMIT ? OFFSET ?";

type ContainerRow = (Option<[u8; 16]>, String, i64, String);
type EntryRow = (i64, i64, Option<bool>, Option<String>, Option<i64>);

/// Private container summary for the authorized desktop caller.
pub(crate) struct Container {
    pub id: [u8; 16],
    pub name: String,
    pub capacity_ml: u32,
}

/// Private ledger snapshot. Withdrawals have neither source name nor ABV.
pub(crate) struct Entry {
    pub position: i64,
    pub volume_ml: u32,
    /// Label recorded at the time of addition, not the current release name.
    pub source_name: Option<String>,
    /// Hundredths of a percent, including zero for a known 0% addition.
    pub abv_bp: Option<u16>,
}

/// Read a one-based page ordered by descending creation time, then descending
/// ID. Validate even the lookahead row; the caller trims it before rendering.
/// Page boundaries can shift after writes between reads.
pub(crate) async fn containers(
    db: &mut SqliteConnection,
    page: u32,
) -> sqlx::Result<Vec<Container>> {
    let offset = page_offset(page)?;
    sqlx::query_as::<_, ContainerRow>(CONTAINERS)
        .bind(LABEL_BYTES as i64)
        .bind(TIMESTAMP_BYTES as i64)
        .bind((PAGE_SIZE + 1) as i64)
        .bind(offset)
        .fetch_all(db)
        .await?
        .into_iter()
        .map(|(id, name, capacity_ml, created_at)| {
            if !valid_text(&name, LABEL_BYTES) || !valid_text(&created_at, TIMESTAMP_BYTES) {
                return Err(invalid_row());
            }
            Ok(Container {
                id: id.ok_or_else(invalid_row)?,
                name,
                capacity_ml: positive_ml(capacity_ml)?,
            })
        })
        .collect()
}

/// Read a one-based ledger page, most recent position first, plus one lookahead.
/// This does not replay the ledger or query live inventory. An absent container
/// and an empty ledger page both return an empty vector if there are no entries.
pub(crate) async fn entries(
    db: &mut SqliteConnection,
    id: [u8; 16],
    page: u32,
) -> sqlx::Result<Vec<Entry>> {
    let offset = page_offset(page)?;
    sqlx::query_as::<_, EntryRow>(ENTRIES)
        .bind(LABEL_BYTES as i64)
        .bind(id)
        .bind((PAGE_SIZE + 1) as i64)
        .bind(offset)
        .fetch_all(db)
        .await?
        .into_iter()
        .map(|(position, volume_ml, source_present, source_name, abv)| {
            if position <= 0 {
                return Err(invalid_row());
            }
            let abv_bp = match (source_present, source_name.as_deref(), abv) {
                (Some(false), None, None) => None,
                (Some(true), Some(name), Some(bp))
                    if valid_text(name, LABEL_BYTES) && (0..=10000).contains(&bp) =>
                {
                    Some(bp as u16)
                }
                _ => return Err(invalid_row()),
            };
            Ok(Entry {
                position,
                volume_ml: positive_ml(volume_ml)?,
                source_name,
                abv_bp,
            })
        })
        .collect()
}

fn page_offset(page: u32) -> sqlx::Result<i64> {
    let skipped = page
        .checked_sub(1)
        .ok_or_else(|| sqlx::Error::InvalidArgument("infinity page must start at 1".into()))?;
    Ok(i64::from(skipped) * PAGE_SIZE as i64)
}

fn positive_ml(value: i64) -> sqlx::Result<u32> {
    u32::try_from(value)
        .ok()
        .filter(|&ml| ml != 0)
        .ok_or_else(invalid_row)
}

fn invalid_row() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored infinity row".into())
}

#[cfg(test)]
mod tests {
    use super::{containers, entries};
    use sqlx::{Connection, SqliteConnection};

    const BLEND: [u8; 16] = [1; 16];
    const OTHER: [u8; 16] = [2; 16];

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        // Match the pending column layout without the production constraints,
        // so type, size and source-shape corruption can reach the reader.
        sqlx::raw_sql(
            "CREATE TABLE infinity (
                 id ANY, name ANY, capacity_ml ANY, revision INTEGER DEFAULT 1,
                 created_at ANY DEFAULT CURRENT_TIMESTAMP
             ) STRICT;
             CREATE TABLE infinity_entry (
                 infinity_id BLOB, position ANY, volume_ml ANY,
                 bottle_id ANY, source_name ANY, abv_bp ANY,
                 created_at TEXT DEFAULT CURRENT_TIMESTAMP
             ) STRICT;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        db
    }

    #[tokio::test]
    async fn container_pages_order_by_creation_then_id_with_one_lookahead() {
        let mut db = database().await;
        sqlx::query(
            "WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n + 1 FROM ids WHERE n < 41)
             INSERT INTO infinity (id, name, capacity_ml, created_at)
             SELECT unhex(printf('%032x', n)), printf('Blend %d', n), 750,
                    CASE WHEN n = 1 THEN '2025-01-02 00:00:00' ELSE '2025-01-01 00:00:00' END
             FROM ids",
        )
        .execute(&mut db)
        .await
        .unwrap();

        let p1 = containers(&mut db, 1).await.unwrap();
        let p2 = containers(&mut db, 2).await.unwrap();
        let p3 = containers(&mut db, 3).await.unwrap();
        let keys = |rows: &[super::Container]| {
            rows.iter()
                .map(|row| u128::from_be_bytes(row.id))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            keys(&p1),
            std::iter::once(1)
                .chain((22..=41).rev())
                .collect::<Vec<_>>()
        );
        assert_eq!(keys(&p2), (2..=22).rev().collect::<Vec<_>>());
        assert_eq!(keys(&p3), [2]);
        assert_eq!(p1[0].name, "Blend 1");
        assert_eq!(p1[0].capacity_ml, 750);
        assert!(containers(&mut db, 4).await.unwrap().is_empty());
        assert!(containers(&mut db, u32::MAX).await.unwrap().is_empty());
        assert!(matches!(
            containers(&mut db, 0).await,
            Err(sqlx::Error::InvalidArgument(_))
        ));

        // ID 21 is beyond the first page's lookahead, but ID 22 is part of it.
        for (id, accepted) in [(21_u128, true), (22, false)] {
            sqlx::query("UPDATE infinity SET name = NULL WHERE id = ?")
                .bind(id.to_be_bytes())
                .execute(&mut db)
                .await
                .unwrap();
            assert_eq!(containers(&mut db, 1).await.is_ok(), accepted);
        }
    }

    #[tokio::test]
    async fn ledger_pages_are_scoped_and_order_by_position_not_timestamp() {
        let mut db = database().await;
        sqlx::query(
            "WITH RECURSIVE positions(n) AS (VALUES(1) UNION ALL SELECT n + 1 FROM positions WHERE n < 41)
             INSERT INTO infinity_entry
             SELECT ?, n, 25, NULL, NULL, NULL, printf('2025-01-01 00:00:%02d', 42 - n)
             FROM positions",
        )
        .bind(BLEND)
        .execute(&mut db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO infinity_entry VALUES (?, 42, 1, NULL, NULL, NULL, CURRENT_TIMESTAMP)",
        )
        .bind(OTHER)
        .execute(&mut db)
        .await
        .unwrap();

        let p1 = entries(&mut db, BLEND, 1).await.unwrap();
        let p2 = entries(&mut db, BLEND, 2).await.unwrap();
        let p3 = entries(&mut db, BLEND, 3).await.unwrap();
        let positions =
            |rows: &[super::Entry]| rows.iter().map(|row| row.position).collect::<Vec<_>>();
        assert_eq!(positions(&p1), (21..=41).rev().collect::<Vec<_>>());
        assert_eq!(positions(&p2), (1..=21).rev().collect::<Vec<_>>());
        assert_eq!(positions(&p3), [1]);
        assert_eq!(positions(&entries(&mut db, OTHER, 1).await.unwrap()), [42]);
        assert!(entries(&mut db, [3; 16], 1).await.unwrap().is_empty());
        assert!(entries(&mut db, BLEND, u32::MAX).await.unwrap().is_empty());
        assert!(matches!(
            entries(&mut db, BLEND, 0).await,
            Err(sqlx::Error::InvalidArgument(_))
        ));
    }

    #[tokio::test]
    async fn ledger_uses_stored_labels_and_distinguishes_withdrawals_from_zero_abv() {
        let mut db = database().await;
        let label = "é".repeat(256); // Exactly 512 UTF-8 bytes.
        sqlx::query(
            "INSERT INTO infinity_entry (infinity_id, position, volume_ml, bottle_id, source_name, abv_bp)
             VALUES (?, 1, 4294967295, zeroblob(16), ?, 0),
                    (?, 2, 1, zeroblob(16), 'Stored source', 10000),
                    (?, 3, 17, NULL, NULL, NULL)",
        )
        .bind(BLEND)
        .bind(&label)
        .bind(BLEND)
        .bind(BLEND)
        .execute(&mut db)
        .await
        .unwrap();
        // There is no live bottle or release table in this fixture.
        let rows = entries(&mut db, BLEND, 1).await.unwrap();
        let values = rows
            .iter()
            .map(|row| (row.volume_ml, row.source_name.as_deref(), row.abv_bp))
            .collect::<Vec<_>>();
        assert_eq!(
            values,
            [
                (17, None, None),
                (1, Some("Stored source"), Some(10000)),
                (u32::MAX, Some(label.as_str()), Some(0))
            ]
        );
    }

    #[tokio::test]
    async fn rejects_malformed_containers() {
        let mut db = database().await;
        sqlx::query(
            "INSERT INTO infinity (id, name, capacity_ml)
             VALUES (zeroblob(16), 'Blend', 4294967295)",
        )
        .execute(&mut db)
        .await
        .unwrap();
        assert_eq!(
            containers(&mut db, 1).await.unwrap()[0].capacity_ml,
            u32::MAX
        );
        for sql in [
            "UPDATE infinity SET id = zeroblob(15)",
            "UPDATE infinity SET id = zeroblob(1048576)",
            "UPDATE infinity SET id = '0123456789abcdef'",
            "UPDATE infinity SET name = NULL",
            "UPDATE infinity SET name = '   '",
            "UPDATE infinity SET name = 'Blend' || char(0) || 'hidden'",
            "UPDATE infinity SET name = replace(hex(zeroblob(129)), '00', 'éé')",
            "UPDATE infinity SET capacity_ml = 0",
            "UPDATE infinity SET capacity_ml = 4294967296",
            "UPDATE infinity SET capacity_ml = 20.5",
            "UPDATE infinity SET created_at = NULL",
        ] {
            let mut tx = db.begin().await.unwrap();
            sqlx::query(sql).execute(&mut *tx).await.unwrap();
            assert!(containers(&mut tx, 1).await.is_err(), "{sql}");
            tx.rollback().await.unwrap();
        }
    }

    #[tokio::test]
    async fn ledger_positions_start_at_one() {
        let mut db = database().await;
        sqlx::query(
            "INSERT INTO infinity_entry (infinity_id, position, volume_ml) VALUES (?, 0, 10)",
        )
        .bind(BLEND)
        .execute(&mut db)
        .await
        .unwrap();
        assert!(entries(&mut db, BLEND, 1).await.is_err());
    }

    #[tokio::test]
    async fn validates_ledger_lookahead_and_does_not_materialize_rows_beyond_it() {
        let mut db = database().await;
        sqlx::query(
            "WITH RECURSIVE positions(n) AS (VALUES(1) UNION ALL SELECT n + 1 FROM positions WHERE n < 22)
             INSERT INTO infinity_entry (infinity_id, position, volume_ml, bottle_id, source_name, abv_bp)
             SELECT ?, n, 25, zeroblob(16), 'Snapshot', 4500 FROM positions",
        )
        .bind(BLEND)
        .execute(&mut db)
        .await
        .unwrap();
        sqlx::query("UPDATE infinity_entry SET volume_ml = 0 WHERE position = 1")
            .execute(&mut db)
            .await
            .unwrap();
        assert_eq!(entries(&mut db, BLEND, 1).await.unwrap().len(), 21);
        assert!(entries(&mut db, BLEND, 2).await.is_err());

        for sql in [
            "UPDATE infinity_entry SET position = 'bad position' WHERE position = 2",
            "UPDATE infinity_entry SET volume_ml = 0 WHERE position = 2",
            "UPDATE infinity_entry SET volume_ml = 4294967296 WHERE position = 2",
            "UPDATE infinity_entry SET volume_ml = '25' WHERE position = 2",
            "UPDATE infinity_entry SET bottle_id = NULL WHERE position = 2",
            "UPDATE infinity_entry SET bottle_id = zeroblob(1048576) WHERE position = 2",
            "UPDATE infinity_entry SET source_name = NULL WHERE position = 2",
            "UPDATE infinity_entry SET source_name = zeroblob(16) WHERE position = 2",
            "UPDATE infinity_entry SET source_name = 'Snapshot' || char(0) || 'hidden' WHERE position = 2",
            "UPDATE infinity_entry SET source_name = replace(hex(zeroblob(129)), '00', 'éé') WHERE position = 2",
            "UPDATE infinity_entry SET abv_bp = NULL WHERE position = 2",
            "UPDATE infinity_entry SET abv_bp = -1 WHERE position = 2",
            "UPDATE infinity_entry SET abv_bp = 10001 WHERE position = 2",
            "UPDATE infinity_entry SET abv_bp = 50.5 WHERE position = 2",
        ] {
            let mut tx = db.begin().await.unwrap();
            sqlx::query(sql).execute(&mut *tx).await.unwrap();
            assert!(entries(&mut tx, BLEND, 1).await.is_err(), "{sql}");
            tx.rollback().await.unwrap();
        }
    }
}
