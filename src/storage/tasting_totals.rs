use sqlx::SqliteConnection;

/// Tasting aggregates for nonarchived physical bottles in one read snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    /// Number of tasting notes, including notes without ratings or tags.
    pub note_count: i64,
    /// Number of notes whose rating is unknown (SQL NULL).
    pub unrated_count: i64,
    /// Number of notes at each exact rating in tenths, indexed from 0 to 100.
    pub rating_histogram: [i64; 101],
    /// Number of notes with no flavor tags.
    pub untagged_count: i64,
    /// At most ten flavors, ordered by note count descending then binary tag ascending.
    pub top_flavors: Vec<FlavorCount>,
    /// Total note-tag occurrences outside the displayed top ten, not distinct tags.
    pub remaining_flavor_occurrences: i64,
}

/// A flavor and the number of separate tasting notes carrying it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlavorCount {
    /// Normalized flavor tag as stored in the journal.
    pub tag: String,
    /// Number of notes with this tag.
    pub note_count: i64,
}

/// Read tasting totals using the caller's existing SQLite read transaction.
///
/// The caller must begin and retain a single transaction across this call and any
/// other dashboard reads. Finished bottles and bottles on retired releases count;
/// archived bottles, history and wishes do not. No note text is read.
pub async fn read(db: &mut SqliteConnection) -> Result<Summary, sqlx::Error> {
    let (note_count, unrated_count, untagged_count, invalid_ratings): (i64, i64, i64, i64) =
        sqlx::query_as(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE t.rating IS NULL),
             COUNT(*) FILTER (WHERE NOT EXISTS
                 (SELECT 1 FROM tasting_tag tt WHERE tt.tasting_id = t.id)),
             COUNT(*) FILTER (WHERE t.rating IS NOT NULL AND
                 (typeof(t.rating) != 'integer' OR t.rating NOT BETWEEN 0 AND 100))
             FROM tasting t JOIN bottle b ON b.id = t.bottle_id
             WHERE b.archive_at IS NULL",
        )
        .fetch_one(&mut *db)
        .await?;
    if invalid_ratings != 0 {
        return Err(sqlx::Error::Protocol(
            "invalid stored tasting rating".into(),
        ));
    }

    let ratings: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT t.rating, COUNT(*) FROM tasting t JOIN bottle b ON b.id = t.bottle_id
         WHERE b.archive_at IS NULL AND t.rating IS NOT NULL
         GROUP BY t.rating ORDER BY t.rating LIMIT 101",
    )
    .fetch_all(&mut *db)
    .await?;
    let mut rating_histogram = [0; 101];
    for (rating, count) in ratings {
        rating_histogram[rating as usize] = count;
    }

    let total_occurrences: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM tasting_tag tt JOIN tasting t ON t.id = tt.tasting_id
         JOIN bottle b ON b.id = t.bottle_id WHERE b.archive_at IS NULL",
    )
    .fetch_one(&mut *db)
    .await?;
    // Limit returned rows and each returned tag's size even if constraints were
    // bypassed in a damaged database; never include stored text in an error.
    let flavors: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT CASE WHEN length(CAST(tt.tag AS BLOB)) BETWEEN 1 AND 64
                     THEN tt.tag ELSE '' END,
                COUNT(*), length(CAST(tt.tag AS BLOB))
         FROM tasting_tag tt JOIN tasting t ON t.id = tt.tasting_id
         JOIN bottle b ON b.id = t.bottle_id WHERE b.archive_at IS NULL
         GROUP BY tt.tag COLLATE BINARY ORDER BY COUNT(*) DESC, tt.tag COLLATE BINARY ASC
         LIMIT 10",
    )
    .fetch_all(db)
    .await?;
    let mut top_flavors = Vec::with_capacity(flavors.len());
    let mut remaining_flavor_occurrences = total_occurrences;
    for (tag, count, byte_len) in flavors {
        if !(1..=64).contains(&byte_len) {
            return Err(sqlx::Error::Protocol("invalid stored flavor tag".into()));
        }
        remaining_flavor_occurrences -= count;
        top_flavors.push(FlavorCount {
            tag,
            note_count: count,
        });
    }
    Ok(Summary {
        note_count,
        unrated_count,
        rating_histogram,
        untagged_count,
        top_flavors,
        remaining_flavor_occurrences,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::{Connection, SqliteConnection};

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE bottle (id INTEGER PRIMARY KEY, archive_at TEXT, status TEXT, release_id INTEGER);\
            CREATE TABLE release (id INTEGER PRIMARY KEY, archive_at TEXT);\
            CREATE TABLE tasting (id INTEGER PRIMARY KEY, bottle_id INTEGER, rating INTEGER);\
            CREATE TABLE tasting_tag (tasting_id INTEGER, tag TEXT, PRIMARY KEY (tasting_id, tag));\
            CREATE TABLE bottle_history (bottle_id INTEGER);\
            CREATE TABLE wish (id INTEGER);")
            .execute(&mut db).await.unwrap();
        db
    }

    #[tokio::test]
    async fn empty_summary_has_explicit_zero_counts() {
        let mut db = database().await;
        let mut tx = db.begin().await.unwrap();
        let result = read(&mut tx).await.unwrap();
        assert_eq!(result.note_count, 0);
        assert_eq!(result.unrated_count, 0);
        assert_eq!(result.rating_histogram, [0; 101]);
        assert_eq!(result.untagged_count, 0);
        assert!(result.top_flavors.is_empty());
        assert_eq!(result.remaining_flavor_occurrences, 0);
    }

    #[tokio::test]
    async fn counts_notes_once_and_ranks_tags_including_finished_and_retired() {
        let mut db = database().await;
        sqlx::raw_sql("INSERT INTO release VALUES (1, NULL), (2, 'retired');\
            INSERT INTO bottle VALUES (1, NULL, 'opened', 1), (2, NULL, 'finished', 2), (3, 'archived', 'sealed', 1);\
            INSERT INTO bottle_history VALUES (1), (1); INSERT INTO wish VALUES (1);\
            INSERT INTO tasting VALUES (1, 1, NULL), (2, 1, 0), (3, 2, 100), (4, 3, 50);\
            INSERT INTO tasting_tag VALUES (1, 'oak'), (2, 'oak'), (2, 'apple'), (3, 'apple'), (4, 'ignored');")
            .execute(&mut db).await.unwrap();
        let mut tx = db.begin().await.unwrap();
        let result = read(&mut tx).await.unwrap();
        assert_eq!(result.note_count, 3);
        assert_eq!(result.unrated_count, 1);
        assert_eq!(result.rating_histogram[0], 1);
        assert_eq!(result.rating_histogram[100], 1);
        assert_eq!(result.rating_histogram.iter().sum::<i64>(), 2);
        assert_eq!(result.untagged_count, 0);
        assert_eq!(
            result.top_flavors,
            vec![
                FlavorCount {
                    tag: "apple".into(),
                    note_count: 2
                },
                FlavorCount {
                    tag: "oak".into(),
                    note_count: 2
                }
            ]
        );
        assert_eq!(result.remaining_flavor_occurrences, 0);
    }

    #[tokio::test]
    async fn top_ten_ties_and_remaining_occurrences_are_exact() {
        let mut db = database().await;
        sqlx::raw_sql(
            "INSERT INTO bottle VALUES (1, NULL, 'sealed', 1);\
            INSERT INTO tasting VALUES (1, 1, NULL), (2, 1, 10), (3, 1, NULL);",
        )
        .execute(&mut db)
        .await
        .unwrap();
        for index in 0..12 {
            let tag = format!("tag{index:02}");
            for note in [1, 2] {
                sqlx::query("INSERT INTO tasting_tag VALUES (?, ?)")
                    .bind(note)
                    .bind(&tag)
                    .execute(&mut db)
                    .await
                    .unwrap();
            }
        }
        let mut tx = db.begin().await.unwrap();
        let result = read(&mut tx).await.unwrap();
        assert_eq!(result.note_count, 3);
        assert_eq!(result.unrated_count, 2);
        assert_eq!(result.rating_histogram[10], 1);
        assert_eq!(result.untagged_count, 1);
        assert_eq!(result.top_flavors.len(), 10);
        for (index, flavor) in result.top_flavors.iter().enumerate() {
            assert_eq!(flavor.tag, format!("tag{index:02}"));
            assert_eq!(flavor.note_count, 2);
        }
        assert_eq!(result.remaining_flavor_occurrences, 4);
    }
}
