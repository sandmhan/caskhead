use crate::domain::{BottleId, Rating, TastingDraft, TastingId, TastingNote};
use sqlx::{QueryBuilder, Sqlite, SqliteConnection};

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

/// Load one note by ID. The caller supplies the same read transaction for
/// the note and tags; malformed stored values are errors, not missing notes.
pub(crate) async fn get(
    db: &mut SqliteConnection,
    id: TastingId,
) -> Result<Option<TastingNote>, sqlx::Error> {
    type Stored = (
        [u8; 16],
        String,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let row = sqlx::query_as::<_, Stored>(
        "SELECT bottle_id, date, rating, nose, palate, finish, notes FROM tasting WHERE id = ?",
    )
    .bind(id.0)
    .fetch_optional(&mut *db)
    .await?;
    let Some((bottle_id, date, rating, nose, palate, finish, notes)) = row else {
        return Ok(None);
    };
    let rating = rating
        .map(Rating::from_tenths)
        .transpose()
        .map_err(|_| invalid_stored_note())?;

    // Read one extra row to detect overflow. Return an invalid empty tag in
    // place of any oversized value so corrupt rows cannot inflate the result.
    let tags: Vec<String> = sqlx::query_scalar(
        "SELECT CASE WHEN length(CAST(tag AS BLOB)) > 64 THEN '' ELSE tag END
         FROM tasting_tag WHERE tasting_id = ? ORDER BY tag COLLATE BINARY LIMIT 33",
    )
    .bind(id.0)
    .fetch_all(db)
    .await?;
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
    Ok(Some(note))
}

fn invalid_stored_note() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored tasting note".into())
}

#[cfg(test)]
mod tests {
    use super::{get, insert};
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
        for (bottle, date, rating, nose) in [
            (&[0; 15][..], "2024-02-29", 75_i64, "oak"),
            (&[0; 16][..], "2023-02-29", 75, "oak"),
            (&[0; 16][..], "2024-02-29", 256, "oak"),
            (&[0; 16][..], "2024-02-29", 75, "\0oak"),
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
        }
    }

    #[tokio::test]
    async fn rejects_noncanonical_tags_and_more_than_32_stored_tags() {
        let mut db = database().await;
        let id = TastingId([1; 16]);
        let mut tx = db.begin().await.unwrap();
        let note = TastingDraft {
            date: "2024-02-29".into(),
            rating: Some(Rating::from_tenths(75).unwrap()),
            tags: (0..32).map(|n| format!("tag{n:02}")).collect(),
            ..Default::default()
        }
        .for_bottle(BottleId([2; 16]))
        .unwrap();
        assert!(insert(&mut tx, id, &note).await.unwrap());
        assert_eq!(get(&mut tx, id).await.unwrap(), Some(note));

        sqlx::query("INSERT INTO tasting_tag (tasting_id, tag) VALUES (?, 'zz')")
            .bind(id.0)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert!(get(&mut tx, id).await.is_err());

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
        }
    }
}
