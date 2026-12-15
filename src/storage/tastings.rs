use crate::domain::{BottleId, Rating, TastingDraft, TastingId, TastingNote};
use sqlx::{QueryBuilder, Sqlite, SqliteConnection};
use std::collections::BTreeMap;

/// Insert a validated note and its flavor tags, or return false if its ID
/// already exists. The caller checks the bottle and owns the transaction,
/// including rollback on any error.
pub(crate) async fn insert(
    db: &mut SqliteConnection,
    id: TastingId,
    note: &TastingNote,
) -> Result<bool, sqlx::Error> {
    let draft = note.details();
    let saved = sqlx::query(
        "INSERT INTO tasting (id, bottle_id, date, rating, nose, palate, finish, notes)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(id) DO NOTHING",
    )
    .bind(id.0)
    .bind(note.bottle_id().0)
    .bind(&draft.date)
    .bind(draft.rating.map(|rating| i64::from(rating.tenths())))
    .bind(draft.nose.as_deref())
    .bind(draft.palate.as_deref())
    .bind(draft.finish.as_deref())
    .bind(draft.notes.as_deref())
    .execute(&mut *db)
    .await?;
    if saved.rows_affected() == 0 {
        return Ok(false);
    }

    if !draft.tags.is_empty() {
        let mut sql = QueryBuilder::<Sqlite>::new("INSERT INTO tasting_tag (tasting_id, tag) ");
        sql.push_values(&draft.tags, |mut row, tag| {
            row.push_bind(id.0).push_bind(tag);
        });
        sql.build().execute(db).await?;
    }
    Ok(true)
}

type StoredNote = (
    [u8; 16],
    [u8; 16],
    String,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

// Substitute an invalid empty string for oversized text so corrupt values
// cannot inflate the result. Preserve NULL and validate everything we decode.
const NOTE_SELECT: &str = "SELECT id, bottle_id,
    CASE WHEN length(CAST(date AS BLOB)) > 10 THEN '' ELSE date END, rating,
    CASE WHEN length(CAST(nose AS BLOB)) > 16384 THEN '' ELSE nose END,
    CASE WHEN length(CAST(palate AS BLOB)) > 16384 THEN '' ELSE palate END,
    CASE WHEN length(CAST(finish AS BLOB)) > 16384 THEN '' ELSE finish END,
    CASE WHEN length(CAST(notes AS BLOB)) > 16384 THEN '' ELSE notes END
    FROM tasting";
const TAG_SELECT: &str = "SELECT tasting_id,
    CASE WHEN length(CAST(tag AS BLOB)) > 64 THEN '' ELSE tag END AS tag
    FROM tasting_tag WHERE tasting_id = ";
// One extra tag detects overflow instead of silently truncating stored data.
const TAG_ORDER_LIMIT: &str = " ORDER BY tasting_tag.tag COLLATE BINARY LIMIT 33";
pub(crate) const HISTORY_PAGE_SIZE: usize = 10;

/// Load one note by ID. The caller supplies the same read transaction for
/// the note and tags; malformed stored values are errors, not missing notes.
pub(crate) async fn get(
    db: &mut SqliteConnection,
    id: TastingId,
) -> Result<Option<TastingNote>, sqlx::Error> {
    let mut sql = QueryBuilder::<Sqlite>::new(NOTE_SELECT);
    sql.push(" WHERE id = ").push_bind(id.0);
    let Some(row) = sql
        .build_query_as::<StoredNote>()
        .fetch_optional(&mut *db)
        .await?
    else {
        return Ok(None);
    };
    let mut tags = load_tags(db, std::slice::from_ref(&row)).await?;
    decode_note(row, tags.remove(&id.0).unwrap_or_default()).map(|(_, note)| Some(note))
}

/// Read up to eleven notes (ten plus lookahead), newest date and then highest
/// ID first. This includes archived bottles; the caller checks bottle existence
/// and supplies a read transaction. A missing or foreign cursor returns `None`,
/// while a valid cursor with no older notes returns `Some` of an empty vector.
pub(crate) async fn page(
    db: &mut SqliteConnection,
    bottle: BottleId,
    before: Option<TastingId>,
) -> Result<Option<Vec<(TastingId, TastingNote)>>, sqlx::Error> {
    let mut sql = QueryBuilder::<Sqlite>::new(NOTE_SELECT);
    sql.push(" WHERE bottle_id = ").push_bind(bottle.0);
    if let Some(cursor) = before {
        let Some(date) = sqlx::query_scalar::<_, String>(
            "SELECT CASE WHEN length(CAST(date AS BLOB)) > 10 THEN '' ELSE date END
             FROM tasting WHERE id = ? AND bottle_id = ?",
        )
        .bind(cursor.0)
        .bind(bottle.0)
        .fetch_optional(&mut *db)
        .await?
        else {
            return Ok(None);
        };
        TastingDraft {
            date: date.clone(),
            ..Default::default()
        }
        .for_bottle(bottle)
        .map_err(|_| invalid_stored_note())?;
        sql.push(" AND (date, id) < (")
            .push_bind(date)
            .push(", ")
            .push_bind(cursor.0)
            .push(")");
    }
    sql.push(" ORDER BY date DESC, id DESC LIMIT ")
        .push_bind((HISTORY_PAGE_SIZE + 1) as i64);
    let rows = sql
        .build_query_as::<StoredNote>()
        .fetch_all(&mut *db)
        .await?;
    let mut tags = load_tags(db, &rows).await?;
    rows.into_iter()
        .map(|row| {
            let stored_tags = tags.remove(&row.0).unwrap_or_default();
            decode_note(row, stored_tags)
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

async fn load_tags(
    db: &mut SqliteConnection,
    notes: &[StoredNote],
) -> Result<BTreeMap<[u8; 16], Vec<String>>, sqlx::Error> {
    let mut tags = BTreeMap::<_, Vec<_>>::new();
    if notes.is_empty() {
        return Ok(tags);
    }
    // Batch the per-note limits into a single statement, including lookahead.
    let mut sql = QueryBuilder::<Sqlite>::new("");
    let mut parts = sql.separated(" UNION ALL ");
    for note in notes {
        parts
            .push("SELECT * FROM (")
            .push_unseparated(TAG_SELECT)
            .push_bind_unseparated(note.0)
            .push_unseparated(TAG_ORDER_LIMIT)
            .push_unseparated(")");
    }
    sql.push(" ORDER BY tasting_id, tag COLLATE BINARY");
    for (id, tag) in sql
        .build_query_as::<([u8; 16], String)>()
        .fetch_all(db)
        .await?
    {
        tags.entry(id).or_default().push(tag);
    }
    Ok(tags)
}

fn decode_note(
    (id, bottle_id, date, rating, nose, palate, finish, notes): StoredNote,
    tags: Vec<String>,
) -> Result<(TastingId, TastingNote), sqlx::Error> {
    let rating = rating
        .map(Rating::from_tenths)
        .transpose()
        .map_err(|_| invalid_stored_note())?;
    let stored_tags = tags.clone();
    let note = TastingDraft {
        date,
        rating,
        tags,
        nose,
        palate,
        finish,
        notes,
    }
    .for_bottle(BottleId(bottle_id))
    .map_err(|_| invalid_stored_note())?;
    // Unlike user input, stored tags must already be canonical and unique.
    if note.details().tags != stored_tags {
        return Err(invalid_stored_note());
    }
    Ok((TastingId(id), note))
}

fn invalid_stored_note() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored tasting note".into())
}

#[cfg(test)]
mod tests {
    use super::{get, insert, page};
    use crate::domain::{BottleId, Rating, TastingDraft, TastingId};
    use sqlx::{Connection, SqliteConnection};

    // Exercise the storage contract without depending on the migration runner.
    // Omit value CHECKs so the reader can be exercised with malformed rows.
    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE tasting (
                id BLOB PRIMARY KEY, bottle_id BLOB NOT NULL, date TEXT NOT NULL,
                rating INTEGER, nose TEXT, palate TEXT, finish TEXT, notes TEXT,
                revision INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             ) STRICT;
             CREATE TABLE tasting_tag (
                tasting_id BLOB NOT NULL REFERENCES tasting(id), tag TEXT NOT NULL,
                PRIMARY KEY (tasting_id, tag)
             ) STRICT;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        db
    }

    #[tokio::test]
    async fn round_trips_same_day_notes_without_conflating_missing_and_zero() {
        let mut db = database().await;
        let bottle = BottleId([4; 16]);
        let draft = TastingDraft {
            date: "2024-02-29".into(),
            ..Default::default()
        };
        let unrated = draft.clone().for_bottle(bottle).unwrap();
        let zero = TastingDraft {
            rating: Some(Rating::from_tenths(0).unwrap()),
            tags: vec![" Zest ".into(), "oak".into(), "OAK".into(), "épicé".into()],
            nose: Some("  Cherry & oak  ".into()),
            palate: Some("Pepper\nthen honey".into()),
            finish: Some("Dry".into()),
            notes: Some("It's ◎".into()),
            ..draft
        }
        .for_bottle(bottle)
        .unwrap();
        let first = TastingId([1; 16]);
        let second = TastingId([2; 16]);

        let mut tx = db.begin().await.unwrap();
        assert!(get(&mut tx, first).await.unwrap().is_none());
        assert!(insert(&mut tx, first, &unrated).await.unwrap());
        assert!(insert(&mut tx, second, &zero).await.unwrap());
        assert!(!insert(&mut tx, first, &zero).await.unwrap());
        tx.commit().await.unwrap();

        assert_eq!(get(&mut db, first).await.unwrap(), Some(unrated));
        assert_eq!(zero.details().tags, ["oak", "zest", "épicé"]);
        assert_eq!(get(&mut db, second).await.unwrap(), Some(zero));
    }

    #[tokio::test]
    async fn history_orders_by_date_then_descending_id_with_exclusive_cursor() {
        let mut db = database().await;
        let bottle = BottleId([4; 16]);
        let newest = TastingId([1; 16]);
        let older_tie = TastingId([2; 16]);
        let newer_tie = TastingId([3; 16]);
        let oldest = TastingId([9; 16]);
        let mut tx = db.begin().await.unwrap();
        let mut expected = Vec::new();
        for (id, date) in [
            (newest, "2024-03-01"),
            (newer_tie, "2024-02-29"),
            (older_tie, "2024-02-29"),
            (oldest, "2024-02-28"),
        ] {
            let note = TastingDraft {
                date: date.into(),
                rating: (id == newer_tie).then(|| Rating::from_tenths(0).unwrap()),
                ..Default::default()
            }
            .for_bottle(bottle)
            .unwrap();
            assert!(insert(&mut tx, id, &note).await.unwrap());
            expected.push((id, note));
        }

        assert_eq!(
            page(&mut tx, bottle, None).await.unwrap(),
            Some(expected.clone())
        );
        assert_eq!(
            page(&mut tx, bottle, Some(newer_tie)).await.unwrap(),
            Some(expected[2..].to_vec())
        );
        assert_eq!(
            page(&mut tx, bottle, Some(oldest)).await.unwrap(),
            Some(vec![])
        );
        tx.commit().await.unwrap();
    }

    #[tokio::test]
    async fn history_reads_an_archived_bottle_and_rejects_foreign_or_missing_cursors() {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE bottle (id BLOB PRIMARY KEY, archive_at TEXT) STRICT;")
            .execute(&mut db)
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../../migrations/007_tasting.sql"))
            .execute(&mut db)
            .await
            .unwrap();
        let archived = BottleId([4; 16]);
        let other = BottleId([5; 16]);
        let empty = BottleId([6; 16]);
        sqlx::query("INSERT INTO bottle (id) VALUES (?), (?), (?)")
            .bind(archived.0)
            .bind(other.0)
            .bind(empty.0)
            .execute(&mut db)
            .await
            .unwrap();
        let draft = TastingDraft {
            date: "2024-02-29".into(),
            ..Default::default()
        };
        let archived_note = draft.clone().for_bottle(archived).unwrap();
        let archived_id = TastingId([1; 16]);
        let other_id = TastingId([2; 16]);
        let mut tx = db.begin().await.unwrap();
        assert!(insert(&mut tx, archived_id, &archived_note).await.unwrap());
        assert!(
            insert(&mut tx, other_id, &draft.for_bottle(other).unwrap())
                .await
                .unwrap()
        );
        sqlx::query("UPDATE bottle SET archive_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(archived.0)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();

        let mut tx = db.begin().await.unwrap();
        assert_eq!(
            page(&mut tx, archived, None).await.unwrap(),
            Some(vec![(archived_id, archived_note)])
        );
        assert_eq!(page(&mut tx, empty, None).await.unwrap(), Some(vec![]));
        for invalid_cursor in [other_id, TastingId([9; 16])] {
            assert_eq!(
                page(&mut tx, archived, Some(invalid_cursor)).await.unwrap(),
                None
            );
        }
    }

    #[tokio::test]
    async fn history_caps_notes_with_lookahead_and_reads_tags_for_each() {
        let mut db = database().await;
        let bottle = BottleId([4; 16]);
        let mut tx = db.begin().await.unwrap();
        let mut expected = Vec::new();
        for byte in (1..=12).rev() {
            let id = TastingId([byte; 16]);
            let note = TastingDraft {
                date: "2024-02-29".into(),
                tags: (0..32)
                    .rev()
                    .map(|tag| format!("note{byte}-tag{tag:02}"))
                    .collect(),
                ..Default::default()
            }
            .for_bottle(bottle)
            .unwrap();
            assert!(insert(&mut tx, id, &note).await.unwrap());
            expected.push((id, note));
        }

        assert_eq!(
            page(&mut tx, bottle, None).await.unwrap(),
            Some(expected[..11].to_vec())
        );
        assert_eq!(
            page(&mut tx, bottle, Some(expected[9].0)).await.unwrap(),
            Some(expected[10..].to_vec())
        );
    }

    #[tokio::test]
    async fn history_rejects_invalid_stored_id_and_cursor_date() {
        let mut db = database().await;
        let bottle = BottleId([4; 16]);
        let mut tx = db.begin().await.unwrap();
        sqlx::query("INSERT INTO tasting (id, bottle_id, date) VALUES (?, ?, '2024-02-29')")
            .bind(&[1_u8; 15][..])
            .bind(bottle.0)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert!(page(&mut tx, bottle, None).await.is_err());

        let cursor = TastingId([2; 16]);
        sqlx::query("INSERT INTO tasting (id, bottle_id, date) VALUES (?, ?, '2023-02-29')")
            .bind(cursor.0)
            .bind(bottle.0)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert!(page(&mut tx, bottle, Some(cursor)).await.is_err());
    }

    #[tokio::test]
    async fn caller_can_roll_back_parent_after_tag_write_fails() {
        let mut db = database().await;
        sqlx::query(
            "CREATE TRIGGER reject_tag BEFORE INSERT ON tasting_tag
             BEGIN SELECT RAISE(ABORT, 'test tag rejection'); END",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let id = TastingId([1; 16]);
        let note = TastingDraft {
            date: "2024-02-29".into(),
            tags: vec!["oak".into()],
            ..Default::default()
        }
        .for_bottle(BottleId([2; 16]))
        .unwrap();

        let mut tx = db.begin().await.unwrap();
        assert!(insert(&mut tx, id, &note).await.is_err());
        tx.rollback().await.unwrap();

        assert!(get(&mut db, id).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn rejects_invalid_stored_note_fields() {
        let mut db = database().await;
        let id = TastingId([1; 16]);
        let oversized = "é".repeat(8193);
        for (bottle, date, rating, nose) in [
            (&[0; 15][..], "2024-02-29", 75_i64, "oak"),
            (&[0; 16][..], "2023-02-29", 75, "oak"),
            (&[0; 16][..], "2024-02-29", 256, "oak"),
            (&[0; 16][..], "2024-02-29", 75, "\0oak"),
            (&[0; 16][..], "2024-02-29", 75, oversized.as_str()),
        ] {
            sqlx::query(
                "INSERT OR REPLACE INTO tasting (id, bottle_id, date, rating, nose)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(id.0)
            .bind(bottle)
            .bind(date)
            .bind(rating)
            .bind(nose)
            .execute(&mut db)
            .await
            .unwrap();
            assert!(get(&mut db, id).await.is_err());
            if let Ok(bottle) = <[u8; 16]>::try_from(bottle) {
                let mut tx = db.begin().await.unwrap();
                assert!(page(&mut tx, BottleId(bottle), None).await.is_err());
                tx.commit().await.unwrap();
            }
        }
    }

    #[tokio::test]
    async fn rejects_noncanonical_tags_and_more_than_32_stored_tags() {
        let mut db = database().await;
        let id = TastingId([1; 16]);
        let bottle = BottleId([2; 16]);
        let mut tx = db.begin().await.unwrap();
        let note = TastingDraft {
            date: "2024-02-29".into(),
            rating: Some(Rating::from_tenths(75).unwrap()),
            tags: (0..32).map(|n| format!("tag{n:02}")).collect(),
            ..Default::default()
        }
        .for_bottle(bottle)
        .unwrap();
        assert!(insert(&mut tx, id, &note).await.unwrap());
        assert_eq!(get(&mut tx, id).await.unwrap(), Some(note));

        sqlx::query("INSERT INTO tasting_tag (tasting_id, tag) VALUES (?, 'zz')")
            .bind(id.0)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert!(get(&mut tx, id).await.is_err());
        assert!(page(&mut tx, bottle, None).await.is_err());

        for tag in [" Oak ".into(), "oak\0".into(), "é".repeat(33)] {
            sqlx::query("DELETE FROM tasting_tag")
                .execute(&mut *tx)
                .await
                .unwrap();
            sqlx::query("INSERT INTO tasting_tag (tasting_id, tag) VALUES (?, ?)")
                .bind(id.0)
                .bind(tag)
                .execute(&mut *tx)
                .await
                .unwrap();
            assert!(get(&mut tx, id).await.is_err());
            assert!(page(&mut tx, bottle, None).await.is_err());
        }
    }
}
