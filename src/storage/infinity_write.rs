use crate::domain::infinity::{LedgerEntry, Source};
use sqlx::SqliteConnection;

/// Insert a new empty container at revision 1. An existing ID is never replaced.
/// The caller validates the fields and owns the write transaction.
pub(crate) async fn create(
    db: &mut SqliteConnection,
    id: [u8; 16],
    name: &str,
    capacity_ml: u32,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO infinity (id, name, capacity_ml) VALUES (?, ?, ?)")
        .bind(id)
        .bind(name)
        .bind(i64::from(capacity_ml))
        .execute(db)
        .await?;
    Ok(())
}

/// Append an entry at the prior revision, which is also the next position.
/// Returns `false` without inserting for a missing container or stale revision.
/// The caller must validate by replay inside its `BEGIN IMMEDIATE` transaction
/// and roll back on error: a failed insert can leave the revision incremented.
pub(crate) async fn append(
    db: &mut SqliteConnection,
    id: [u8; 16],
    revision: i64,
    entry: &LedgerEntry<Source>,
) -> sqlx::Result<bool> {
    let updated =
        sqlx::query("UPDATE infinity SET revision = revision + 1 WHERE id = ? AND revision = ?")
            .bind(id)
            .bind(revision)
            .execute(&mut *db)
            .await?;
    if updated.rows_affected() == 0 {
        return Ok(false);
    }

    let (volume_ml, bottle_id, source_name, abv_bp) = match entry {
        LedgerEntry::Add {
            source,
            volume_ml,
            abv_bp,
        } => (
            *volume_ml,
            Some(source.bottle.0),
            Some(source.name.as_str()),
            Some(i64::from(*abv_bp)),
        ),
        LedgerEntry::Withdraw { volume_ml } => (*volume_ml, None, None, None),
    };
    sqlx::query(
        "INSERT INTO infinity_entry (infinity_id, position, volume_ml, bottle_id, source_name, abv_bp)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(revision)
    .bind(i64::from(volume_ml))
    .bind(bottle_id)
    .bind(source_name)
    .bind(abv_bp)
    .execute(db)
    .await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::{append, create};
    use crate::domain::{
        BottleId,
        infinity::{LedgerEntry, Source},
    };
    use sqlx::{Connection, SqliteConnection};

    const BLEND: [u8; 16] = [1; 16];
    const BOTTLE: [u8; 16] = [2; 16];
    const MISSING: [u8; 16] = [3; 16];

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE bottle (id BLOB PRIMARY KEY CHECK(length(id) = 16)) STRICT;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        sqlx::raw_sql(include_str!("../../migrations/011_infinity.sql"))
            .execute(&mut db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO bottle (id) VALUES (?)")
            .bind(BOTTLE)
            .execute(&mut db)
            .await
            .unwrap();
        db
    }

    fn addition(bottle: [u8; 16], name: &str, volume_ml: u32, abv_bp: u16) -> LedgerEntry<Source> {
        LedgerEntry::Add {
            source: Source {
                bottle: BottleId(bottle),
                name: name.into(),
            },
            volume_ml,
            abv_bp,
        }
    }

    async fn header(db: &mut SqliteConnection) -> (String, i64, i64) {
        sqlx::query_as("SELECT name, capacity_ml, revision FROM infinity WHERE id = ?")
            .bind(BLEND)
            .fetch_one(db)
            .await
            .unwrap()
    }

    type EntryRow = (i64, i64, Option<[u8; 16]>, Option<String>, Option<i64>);

    async fn entries(db: &mut SqliteConnection) -> Vec<EntryRow> {
        sqlx::query_as(
            "SELECT position, volume_ml, bottle_id, source_name, abv_bp
             FROM infinity_entry WHERE infinity_id = ? ORDER BY position",
        )
        .bind(BLEND)
        .fetch_all(db)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn preserves_order_source_snapshots_and_withdrawal_nulls() {
        let mut db = database().await;
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        create(&mut tx, BLEND, "Blénd 'A'", u32::MAX).await.unwrap();
        let capacity = i64::from(u32::MAX);
        assert_eq!(header(&mut tx).await, ("Blénd 'A'".into(), capacity, 1));
        let name = " Édition 'one' ";
        let ledger = [
            addition(BOTTLE, name, u32::MAX, 0),
            LedgerEntry::Withdraw {
                volume_ml: u32::MAX,
            },
            addition(BOTTLE, "renamed source", 57, 10_000),
        ];
        for (revision, entry) in (1..).zip(&ledger) {
            assert!(append(&mut tx, BLEND, revision, entry).await.unwrap());
        }
        tx.commit().await.unwrap();
        assert_eq!(header(&mut db).await, ("Blénd 'A'".into(), capacity, 4));
        assert_eq!(
            entries(&mut db).await,
            [
                (1, capacity, Some(BOTTLE), Some(name.into()), Some(0)),
                (2, capacity, None, None, None),
                (
                    3,
                    57,
                    Some(BOTTLE),
                    Some("renamed source".into()),
                    Some(10_000)
                ),
            ]
        );
    }

    #[tokio::test]
    async fn duplicate_create_errors_and_append_conflicts_do_not_write() {
        let mut db = database().await;
        let entry = addition(BOTTLE, "source", 20, 4000);
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        create(&mut tx, BLEND, "Original", 200).await.unwrap();
        assert!(append(&mut tx, BLEND, 1, &entry).await.unwrap());
        tx.commit().await.unwrap();

        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let error = create(&mut tx, BLEND, "Replacement", 300)
            .await
            .unwrap_err();
        assert!(error.as_database_error().unwrap().is_unique_violation());
        tx.rollback().await.unwrap();

        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let withdraw = LedgerEntry::Withdraw { volume_ml: 10 };
        assert!(!append(&mut tx, BLEND, 1, &withdraw).await.unwrap());
        assert!(!append(&mut tx, MISSING, 2, &withdraw).await.unwrap());
        tx.commit().await.unwrap();
        assert_eq!(header(&mut db).await, ("Original".into(), 200, 2));
        assert_eq!(
            entries(&mut db).await,
            [(1, 20, Some(BOTTLE), Some("source".into()), Some(4000))]
        );
    }

    #[tokio::test]
    async fn failed_insert_rolls_back_revision_and_leaves_position_reusable() {
        let mut db = database().await;
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        create(&mut tx, BLEND, "Original", 200).await.unwrap();
        let entry = addition(BOTTLE, "source", 20, 4000);
        assert!(append(&mut tx, BLEND, 1, &entry).await.unwrap());
        tx.commit().await.unwrap();
        let before = entries(&mut db).await;

        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        let error = append(&mut tx, BLEND, 2, &addition(MISSING, "missing", 10, 6000))
            .await
            .unwrap_err();
        assert!(
            error
                .as_database_error()
                .unwrap()
                .is_foreign_key_violation()
        );
        assert_eq!(header(&mut tx).await.2, 3);
        tx.rollback().await.unwrap();
        assert_eq!(header(&mut db).await.2, 2);
        assert_eq!(entries(&mut db).await, before);

        let mut tx = db.begin_with("BEGIN IMMEDIATE").await.unwrap();
        assert!(
            append(&mut tx, BLEND, 2, &LedgerEntry::Withdraw { volume_ml: 10 })
                .await
                .unwrap()
        );
        tx.commit().await.unwrap();
        assert_eq!(header(&mut db).await.2, 3);
        let mut expected = before;
        expected.push((2, 10, None, None, None));
        assert_eq!(entries(&mut db).await, expected);
    }
}
