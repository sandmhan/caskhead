//! Per-bottle catalog breakdowns for the owner analytics snapshot.

use sqlx::SqliteConnection;

const TOP_LIMIT: i64 = 10;
// Category has the release draft's byte limit. Distillery names have no schema
// length limit, so guard against unbounded labels from legacy/edited databases.
const CATEGORY_BYTES: i64 = 512;
const DISTILLERY_NAME_BYTES: i64 = 16 * 1024;

const COUNTS: &str = "
    SELECT count(*), count(r.type), count(d.id)
    FROM bottle AS b
    LEFT JOIN release AS r ON r.id = b.release_id
    LEFT JOIN distillery AS d ON d.id = r.distillery_id
    WHERE b.archive_at IS NULL";

const TOP_CATEGORIES: &str = "
    SELECT CASE WHEN octet_length(r.type) <= ? THEN r.type END, count(*) AS bottle_count
    FROM bottle AS b
    JOIN release AS r ON r.id = b.release_id
    WHERE b.archive_at IS NULL AND r.type IS NOT NULL
    GROUP BY r.type COLLATE BINARY
    ORDER BY bottle_count DESC, r.type COLLATE BINARY ASC
    LIMIT ?";

const TOP_DISTILLERIES: &str = "
    WITH top AS (
        SELECT d.id, count(*) AS bottle_count
        FROM bottle AS b
        JOIN release AS r ON r.id = b.release_id
        JOIN distillery AS d ON d.id = r.distillery_id
        WHERE b.archive_at IS NULL
        GROUP BY d.id
        ORDER BY bottle_count DESC, d.id ASC
        LIMIT ?
    )
    SELECT top.id, CASE WHEN octet_length(d.name) <= ? THEN d.name END, top.bottle_count
    FROM top JOIN distillery AS d ON d.id = top.id
    ORDER BY top.bottle_count DESC, top.id ASC";

/// Category and distillery breakdowns of current, nonarchived bottles.
#[derive(Debug, PartialEq, Eq)]
pub struct Summary {
    /// Breakdown by exact release category, with binary text ordering for ties.
    pub categories: Breakdown<Category>,
    /// Breakdown by distillery UUID, with ascending UUID byte order for ties.
    pub distilleries: Breakdown<Distillery>,
}

/// Up to ten known groups, plus counts for omitted and unknown bottles.
#[derive(Debug, PartialEq, Eq)]
pub struct Breakdown<T> {
    /// Highest bottle counts first; ties follow the dimension's documented order.
    pub top: Vec<T>,
    /// Number of bottles in known groups outside the top ten, not a group count.
    pub remaining_bottles: i64,
    /// Number of bottles without a known value for this dimension.
    pub unknown_bottles: i64,
}

/// Bottle count for one exact `release.type` value.
#[derive(Debug, PartialEq, Eq)]
pub struct Category {
    /// Stored category text, without case folding or relabeling.
    pub category: String,
    /// Number of nonarchived bottles in this category.
    pub bottle_count: i64,
}

/// Bottle count for one distillery, independent of other distilleries' names.
#[derive(Debug, PartialEq, Eq)]
pub struct Distillery {
    /// Stable distillery UUID in network byte order.
    pub id: [u8; 16],
    /// Current stored distillery name.
    pub name: String,
    /// Number of nonarchived bottles assigned to this distillery.
    pub bottle_count: i64,
}

/// Read catalog breakdowns in the caller's existing SQLite read transaction.
///
/// Counts each nonarchived bottle once per dimension, including finished
/// bottles and bottles on retired releases. History and wishes are not read.
/// Missing categories or distilleries count as unknown, never as a top group.
/// Returns an error rather than truncating any selected category over 512 bytes
/// or distillery name over 16 KiB. Does not start or end a transaction.
pub async fn read(db: &mut SqliteConnection) -> Result<Summary, sqlx::Error> {
    let (total, known_categories, known_distilleries) =
        sqlx::query_as::<_, (i64, i64, i64)>(COUNTS)
            .fetch_one(&mut *db)
            .await?;
    let categories = sqlx::query_as::<_, (Option<String>, i64)>(TOP_CATEGORIES)
        .bind(CATEGORY_BYTES)
        .bind(TOP_LIMIT)
        .fetch_all(&mut *db)
        .await?
        .into_iter()
        .map(|(category, bottle_count)| {
            Ok(Category {
                category: catalog_label(category)?,
                bottle_count,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    let distilleries = sqlx::query_as::<_, ([u8; 16], Option<String>, i64)>(TOP_DISTILLERIES)
        .bind(TOP_LIMIT)
        .bind(DISTILLERY_NAME_BYTES)
        .fetch_all(db)
        .await?
        .into_iter()
        .map(|(id, name, bottle_count)| {
            Ok(Distillery {
                id,
                name: catalog_label(name)?,
                bottle_count,
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;

    // Each dimension partitions the same snapshot into disjoint groups, so
    // neither sum exceeds its exact known count from SQLite.
    Ok(Summary {
        categories: Breakdown {
            remaining_bottles: known_categories
                - categories.iter().map(|row| row.bottle_count).sum::<i64>(),
            unknown_bottles: total - known_categories,
            top: categories,
        },
        distilleries: Breakdown {
            remaining_bottles: known_distilleries
                - distilleries.iter().map(|row| row.bottle_count).sum::<i64>(),
            unknown_bottles: total - known_distilleries,
            top: distilleries,
        },
    })
}

fn catalog_label(label: Option<String>) -> Result<String, sqlx::Error> {
    // The query already applied the field-specific byte bound. Reject blank or
    // NUL-containing labels rather than showing a misleading chart or table.
    label
        .filter(|text| !text.trim().is_empty() && !text.contains('\0'))
        .ok_or_else(|| sqlx::Error::Protocol("invalid stored catalog label".into()))
}

#[cfg(test)]
mod tests {
    use super::read;
    use sqlx::{Connection, SqliteConnection};

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for migration in [
            include_str!("../../migrations/001_distillery.sql"),
            include_str!("../../migrations/002_origin.sql"),
            include_str!("../../migrations/003_inventory.sql"),
            include_str!("../../migrations/008_wishlist.sql"),
        ] {
            sqlx::raw_sql(migration).execute(&mut db).await.unwrap();
        }
        db
    }

    const CATALOG_FIXTURE: &str = "
        WITH RECURSIVE ids(n) AS (VALUES(13) UNION ALL SELECT n-1 FROM ids WHERE n > 1)
        INSERT INTO distillery (id, name)
        SELECT unhex(printf('%032x', n)),
               CASE WHEN n IN (1, 12) THEN 'Same name' WHEN n = 2 THEN 'Zulu'
                    ELSE printf('Distillery %02d', n) END
        FROM ids;

        WITH RECURSIVE ids(n) AS (VALUES(13) UNION ALL SELECT n-1 FROM ids WHERE n > 1)
        INSERT INTO release (id, distillery_id, name, type, archive_at)
        SELECT unhex(printf('%032x', n)), unhex(printf('%032x', n)), 'Fixture',
               CASE n WHEN 1 THEN 'rye' WHEN 2 THEN 'Rye' ELSE printf('Style %02d', n) END,
               CASE WHEN n = 1 THEN '2024-01-01' END
        FROM ids;
        INSERT INTO release (id, distillery_id, name, type) VALUES
            (unhex(printf('%032x', 14)), unhex(printf('%032x', 12)), 'No category', NULL),
            (unhex(printf('%032x', 15)), NULL, 'No distillery', 'Rye'),
            (unhex(printf('%032x', 16)), NULL, 'Neither', NULL),
            (unhex(printf('%032x', 17)), NULL, 'Wanted only', 'Wish category');

        WITH RECURSIVE purchases(n) AS (VALUES(24) UNION ALL SELECT n-1 FROM purchases WHERE n > 1)
        INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
        SELECT unhex(printf('%032x', n)), unhex(printf('%032x', (n+1)/2)), 700, 700, 'sealed'
        FROM purchases;
        INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, archive_at) VALUES
            (unhex(printf('%032x', 25)), unhex(printf('%032x', 13)), 700, 0, 'finished', NULL),
            (unhex(printf('%032x', 26)), unhex(printf('%032x', 14)), 700, 700, 'sealed', NULL),
            (unhex(printf('%032x', 27)), unhex(printf('%032x', 15)), 700, 700, 'sealed', NULL),
            (unhex(printf('%032x', 28)), unhex(printf('%032x', 16)), 700, 700, 'sealed', NULL),
            (unhex(printf('%032x', 29)), unhex(printf('%032x', 13)), 700, 700, 'sealed', '2024-01-01'),
            (unhex(printf('%032x', 30)), unhex(printf('%032x', 16)), 700, 700, 'sealed', '2024-01-01'),
            (unhex(printf('%032x', 31)), unhex(printf('%032x', 14)), 700, 700, 'sealed', NULL);
        UPDATE bottle SET release_id = unhex(printf('%032x', 1)), revision = 2
        WHERE id = unhex(printf('%032x', 25));
        INSERT INTO wishlist (id, release_id, priority)
        VALUES (zeroblob(16), unhex(printf('%032x', 17)), 'normal');";

    fn id(n: u8) -> [u8; 16] {
        let mut bytes = [0; 16];
        bytes[15] = n;
        bytes
    }

    #[tokio::test]
    async fn ranks_current_bottles_by_count_then_binary_key_and_keeps_exact_tail() {
        let mut db = database().await;
        sqlx::raw_sql(CATALOG_FIXTURE)
            .execute(&mut db)
            .await
            .unwrap();
        sqlx::query("PRAGMA query_only = ON")
            .execute(&mut db)
            .await
            .unwrap();
        let mut tx = db.begin().await.unwrap();
        let summary = read(&mut tx).await.unwrap();
        tx.rollback().await.unwrap();

        let mut categories = vec![("Rye".to_owned(), 3), ("rye".to_owned(), 3)];
        categories.extend((3..=10).map(|n| (format!("Style {n:02}"), 2)));
        assert_eq!(
            summary
                .categories
                .top
                .into_iter()
                .map(|row| (row.category, row.bottle_count))
                .collect::<Vec<_>>(),
            categories
        );
        assert_eq!(summary.categories.remaining_bottles, 4);
        assert_eq!(summary.categories.unknown_bottles, 3);

        let mut distilleries = vec![
            (id(12), "Same name".to_owned(), 4),
            (id(1), "Same name".to_owned(), 3),
            (id(2), "Zulu".to_owned(), 2),
        ];
        distilleries.extend((3..=9).map(|n| (id(n), format!("Distillery {n:02}"), 2)));
        assert_eq!(
            summary
                .distilleries
                .top
                .into_iter()
                .map(|row| (row.id, row.name, row.bottle_count))
                .collect::<Vec<_>>(),
            distilleries
        );
        assert_eq!(summary.distilleries.remaining_bottles, 4);
        assert_eq!(summary.distilleries.unknown_bottles, 2);
    }

    const UNKNOWN_FIXTURE: &str = "
        INSERT INTO release (id, name) VALUES (zeroblob(16), 'No catalog groups');
        INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
        VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed');";

    #[tokio::test]
    async fn distinguishes_empty_collection_from_unknown_groups() {
        let mut db = database().await;
        for unknown in [0, 1] {
            if unknown == 1 {
                sqlx::raw_sql(UNKNOWN_FIXTURE)
                    .execute(&mut db)
                    .await
                    .unwrap();
            }
            let mut tx = db.begin().await.unwrap();
            let summary = read(&mut tx).await.unwrap();
            tx.rollback().await.unwrap();
            assert!(summary.categories.top.is_empty());
            assert_eq!(summary.categories.remaining_bottles, 0);
            assert_eq!(summary.categories.unknown_bottles, unknown);
            assert!(summary.distilleries.top.is_empty());
            assert_eq!(summary.distilleries.remaining_bottles, 0);
            assert_eq!(summary.distilleries.unknown_bottles, unknown);
        }
    }

    #[tokio::test]
    async fn rejects_oversized_top_labels_without_echoing_private_text() {
        for update in [
            "UPDATE release SET type = ?, revision = revision + 1 WHERE id = unhex(printf('%032x', 1))",
            "UPDATE distillery SET name = ? WHERE id = unhex(printf('%032x', 1))",
        ] {
            let mut db = database().await;
            sqlx::raw_sql(CATALOG_FIXTURE)
                .execute(&mut db)
                .await
                .unwrap();
            sqlx::query(update)
                .bind("Private fixture".repeat(2048))
                .execute(&mut db)
                .await
                .unwrap();
            let mut tx = db.begin().await.unwrap();
            let error = read(&mut tx).await.unwrap_err();
            assert!(
                matches!(&error, sqlx::Error::Protocol(message) if message == "invalid stored catalog label")
            );
            assert!(!format!("{error:?}").contains("Private fixture"));
            tx.rollback().await.unwrap();
        }
    }
}
