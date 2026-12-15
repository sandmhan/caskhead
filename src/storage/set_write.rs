//! Collectible-set writes on a caller-owned SQLite writer transaction.

use crate::domain::{BottleId, valid_text};
use sqlx::{QueryBuilder, Sqlite, SqliteConnection};

const MAX_SLOTS: usize = 128;
const TEXT_BYTES: usize = 512;

/// Insert a new set at revision 1 with one empty slot per label, in input order.
/// Labels are stored verbatim, including duplicates. An ID collision never
/// overwrites the set. Call inside `BEGIN IMMEDIATE` and roll back on error:
/// a failed slot insert can leave the new set header in the transaction.
pub(crate) async fn create(
    db: &mut SqliteConnection,
    id: [u8; 16],
    name: &str,
    labels: &[&str],
) -> sqlx::Result<()> {
    if !valid_text(name, TEXT_BYTES) {
        return Err(sqlx::Error::InvalidArgument("invalid set name".into()));
    }
    if !(1..=MAX_SLOTS).contains(&labels.len()) {
        return Err(sqlx::Error::InvalidArgument(
            "invalid set slot count".into(),
        ));
    }
    if labels.iter().any(|label| !valid_text(label, TEXT_BYTES)) {
        return Err(sqlx::Error::InvalidArgument(
            "invalid set slot label".into(),
        ));
    }

    sqlx::query("INSERT INTO collectible_set (id, name, slot_count) VALUES (?, ?, ?)")
        .bind(id)
        .bind(name)
        .bind(labels.len() as i64)
        .execute(&mut *db)
        .await?;

    let mut sql = QueryBuilder::<Sqlite>::new("INSERT INTO slot (set_id, position, label) ");
    sql.push_values(
        labels.iter().copied().enumerate(),
        |mut row, (index, label)| {
            row.push_bind(id)
                .push_bind((index + 1) as i64)
                .push_bind(label);
        },
    );
    sql.build().execute(db).await?;
    Ok(())
}

/// Change a one-based slot at the reviewed set `revision`. Pass a physical
/// bottle ID and its reviewed revision to link or replace, or `None` to clear.
/// Returns the new set revision on change. `Ok(None)` means
/// no write if the set or slot is missing, either revision is stale, the new
/// bottle is missing, archived or already in this set, or the slot is already
/// empty when unlinking. Reload before attempting a different edit.
/// An old link may be replaced or cleared even if its bottle is now archived.
/// Call inside `BEGIN IMMEDIATE` and roll back on error: the caller commits
/// the slot update and set revision together. No inventory row is updated.
pub(crate) async fn apply(
    db: &mut SqliteConnection,
    id: [u8; 16],
    revision: i64,
    position: usize,
    link: Option<(BottleId, i64)>,
) -> sqlx::Result<Option<i64>> {
    if !(1..=MAX_SLOTS).contains(&position) {
        return Ok(None);
    }
    let (bottle_id, bottle_revision) = link.map(|(bottle, rev)| (bottle.0, rev)).unzip();
    let updated = sqlx::query(
        "UPDATE slot SET bottle_id = ?1
         WHERE set_id = ?2 AND position = ?3 AND bottle_id IS NOT ?1
           AND EXISTS (SELECT 1 FROM collectible_set
                       WHERE id = ?2 AND revision = ?4 AND slot_count >= ?3)
           AND (?1 IS NULL OR (
                EXISTS (SELECT 1 FROM bottle
                        WHERE id = ?1 AND revision = ?5 AND archive_at IS NULL)
                AND NOT EXISTS (SELECT 1 FROM slot WHERE set_id = ?2 AND bottle_id = ?1)
           ))",
    )
    .bind(bottle_id)
    .bind(id)
    .bind(position as i64)
    .bind(revision)
    .bind(bottle_revision)
    .execute(&mut *db)
    .await?;
    if updated.rows_affected() == 0 {
        return Ok(None);
    }

    let next = sqlx::query_scalar(
        "UPDATE collectible_set SET revision = revision + 1
         WHERE id = ? AND revision = ? RETURNING revision",
    )
    .bind(id)
    .bind(revision)
    .fetch_one(db)
    .await?;
    Ok(Some(next))
}

#[cfg(test)]
mod tests {
    use super::{apply, create};
    use crate::domain::BottleId;
    use sqlx::{Connection, SqliteConnection};

    const SET: [u8; 16] = [1; 16];
    const OTHER_SET: [u8; 16] = [2; 16];
    const FIRST: BottleId = BottleId([3; 16]);
    const SECOND: BottleId = BottleId([4; 16]);
    const MISSING: BottleId = BottleId([5; 16]);
    const RELEASE: [u8; 16] = [6; 16];

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::query("PRAGMA foreign_keys = ON")
            .execute(&mut db)
            .await
            .unwrap();
        for migration in &crate::storage::MIGRATIONS[..12] {
            sqlx::raw_sql(migration).execute(&mut db).await.unwrap();
        }
        sqlx::query("INSERT INTO release (id, name, archive_at) VALUES (?, 'Retired', 'now')")
            .bind(RELEASE)
            .execute(&mut db)
            .await
            .unwrap();
        for (bottle, remaining, status) in [(FIRST, 250, "opened"), (SECOND, 0, "finished")] {
            sqlx::query(
                "INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
                 VALUES (?, ?, 750, ?, ?)",
            )
            .bind(bottle.0)
            .bind(RELEASE)
            .bind(remaining)
            .bind(status)
            .execute(&mut db)
            .await
            .unwrap();
        }
        db
    }

    async fn header(db: &mut SqliteConnection) -> Option<(String, i64, i64)> {
        sqlx::query_as("SELECT name, slot_count, revision FROM collectible_set WHERE id = ?")
            .bind(SET)
            .fetch_optional(db)
            .await
            .unwrap()
    }

    type Slot = (i64, String, Option<[u8; 16]>);

    async fn slots(db: &mut SqliteConnection) -> Vec<Slot> {
        sqlx::query_as(
            "SELECT position, label, bottle_id FROM slot WHERE set_id = ? ORDER BY position",
        )
        .bind(SET)
        .fetch_all(db)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn create_validates_bounds_and_preserves_exact_order_and_duplicate_labels() {
        let mut db = database().await;
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let max_text = "é".repeat(256);
        let too_long = format!("{max_text}x");
        for (name, labels) in [
            ("Set", vec![]),
            ("Set", vec!["a"; 129]),
            ("\u{2003}", vec!["a"]),
            ("A\0B", vec!["a"]),
            (too_long.as_str(), vec!["a"]),
            ("Set", vec!["a", "\u{2003}"]),
            ("Set", vec!["a", "A\0B"]),
            ("Set", vec![too_long.as_str()]),
        ] {
            assert!(matches!(
                create(&mut tx, SET, name, &labels).await,
                Err(sqlx::Error::InvalidArgument(_))
            ));
            assert_eq!(header(&mut tx).await, None);
            assert!(slots(&mut tx).await.is_empty());
        }

        let mut labels = vec![" Z 'é' "; 128];
        labels[1] = &max_text;
        labels[127] = "First alphabetically";
        create(&mut tx, SET, &max_text, &labels).await.unwrap();
        let error = create(&mut tx, SET, "Replacement", &["different"])
            .await
            .unwrap_err();
        assert!(error.as_database_error().unwrap().is_unique_violation());
        tx.commit().await.unwrap();

        assert_eq!(header(&mut db).await, Some((max_text.clone(), 128, 1)));
        let expected: Vec<Slot> = (1..)
            .zip(labels)
            .map(|(p, label)| (p, label.into(), None))
            .collect();
        assert_eq!(slots(&mut db).await, expected);
    }

    #[tokio::test]
    async fn link_replace_and_unlink_require_reviewed_revisions_and_do_not_edit_bottles() {
        let mut db = database().await;
        let first = Some((FIRST, 1));
        let second = Some((SECOND, 1));
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        create(&mut tx, SET, "Set", &["A", "B"]).await.unwrap();
        create(&mut tx, OTHER_SET, "Other", &["A"]).await.unwrap();
        assert_eq!(apply(&mut tx, SET, 1, 1, first).await.unwrap(), Some(2));
        assert_eq!(
            apply(&mut tx, OTHER_SET, 1, 1, first).await.unwrap(),
            Some(2)
        );
        for (set, revision, position, link) in [
            (MISSING.0, 2, 1, second),
            (SET, 1, 1, second),
            (SET, 1, 1, None),
            (SET, 2, 0, second),
            (SET, 2, 3, second),
            (SET, 2, usize::MAX, second),
            (SET, 2, 1, Some((MISSING, 1))),
            (SET, 2, 1, Some((SECOND, 2))),
            (SET, 2, 1, first),
            (SET, 2, 2, None),
            (SET, 2, 2, first),
        ] {
            assert_eq!(
                apply(&mut tx, set, revision, position, link).await.unwrap(),
                None
            );
        }
        let linked: [Slot; 2] = [(1, "A".into(), Some(FIRST.0)), (2, "B".into(), None)];
        assert_eq!(slots(&mut tx).await, linked);
        assert_eq!(header(&mut tx).await.unwrap().2, 2);
        tx.commit().await.unwrap();

        // External inventory changes must not remove an existing link.
        sqlx::query("UPDATE bottle SET archive_at = 'now', revision = revision + 1 WHERE id = ?")
            .bind(FIRST.0)
            .execute(&mut db)
            .await
            .unwrap();
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        assert_eq!(slots(&mut tx).await, linked);
        assert_eq!(
            apply(&mut tx, SET, 2, 2, Some((FIRST, 2))).await.unwrap(),
            None
        );
        assert_eq!(
            apply(&mut tx, OTHER_SET, 2, 1, None).await.unwrap(),
            Some(3)
        );
        assert_eq!(
            apply(&mut tx, OTHER_SET, 3, 1, Some((FIRST, 2)))
                .await
                .unwrap(),
            None
        );
        assert_eq!(apply(&mut tx, SET, 2, 1, second).await.unwrap(), Some(3));
        assert_eq!(slots(&mut tx).await[0].2, Some(SECOND.0));
        assert_eq!(apply(&mut tx, SET, 3, 1, None).await.unwrap(), Some(4));
        tx.commit().await.unwrap();
        assert_eq!(header(&mut db).await.unwrap().2, 4);
        assert_eq!(
            slots(&mut db).await,
            [(1, "A".into(), None), (2, "B".into(), None)]
        );
        let state: Vec<(i64, i64, String)> =
            sqlx::query_as("SELECT revision, remaining_ml, status FROM bottle ORDER BY id")
                .fetch_all(&mut db)
                .await
                .unwrap();
        assert_eq!(
            state,
            [(2, 250, "opened".into()), (1, 0, "finished".into())]
        );
        let history: Vec<([u8; 16], i64)> =
            sqlx::query_as("SELECT bottle_id, revision FROM bottle_history")
                .fetch_all(&mut db)
                .await
                .unwrap();
        assert_eq!(history, [(FIRST.0, 1)]);
    }

    #[tokio::test]
    async fn caller_can_roll_back_failed_slot_creation_and_revision_change() {
        let mut db = database().await;
        sqlx::query(
            "CREATE TEMP TRIGGER reject_slot BEFORE INSERT ON slot WHEN NEW.position = 2
             BEGIN SELECT RAISE(ABORT, 'synthetic slot failure'); END",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        assert!(create(&mut tx, SET, "Set", &["A", "B"]).await.is_err());
        assert_eq!(header(&mut tx).await.unwrap().2, 1);
        tx.rollback().await.unwrap();
        assert_eq!(header(&mut db).await, None);
        assert!(slots(&mut db).await.is_empty());

        sqlx::query("DROP TRIGGER reject_slot")
            .execute(&mut db)
            .await
            .unwrap();
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        create(&mut tx, SET, "Set", &["A", "B"]).await.unwrap();
        assert_eq!(
            apply(&mut tx, SET, 1, 1, Some((FIRST, 1))).await.unwrap(),
            Some(2)
        );
        tx.commit().await.unwrap();
        let before = slots(&mut db).await;
        sqlx::query(
            "CREATE TEMP TRIGGER reject_revision BEFORE UPDATE ON collectible_set
             BEGIN SELECT RAISE(ABORT, 'synthetic revision failure'); END",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        assert!(apply(&mut tx, SET, 2, 1, Some((SECOND, 1))).await.is_err());
        assert_eq!(slots(&mut tx).await[0].2, Some(SECOND.0));
        tx.rollback().await.unwrap();
        assert_eq!(header(&mut db).await.unwrap().2, 2);
        assert_eq!(slots(&mut db).await, before);

        sqlx::query("DROP TRIGGER reject_revision")
            .execute(&mut db)
            .await
            .unwrap();
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        assert_eq!(
            apply(&mut tx, SET, 2, 1, Some((SECOND, 1))).await.unwrap(),
            Some(3)
        );
        tx.commit().await.unwrap();
        assert_eq!(slots(&mut db).await[0].2, Some(SECOND.0));
    }
}
