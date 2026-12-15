use crate::domain::{BottleId, WishId};
use sqlx::SqliteConnection;

/// Record the conversion without replacing an existing link. Return `false`
/// if either ID is already linked. The caller owns the transaction and checks
/// the parents and target before writing.
pub(crate) async fn insert(
    db: &mut SqliteConnection,
    wish: WishId,
    bottle: BottleId,
) -> Result<bool, sqlx::Error> {
    let saved = sqlx::query(
        "INSERT INTO wishlist_conversion (wish_id, bottle_id) VALUES (?, ?)
         ON CONFLICT(wish_id) DO NOTHING
         ON CONFLICT(bottle_id) DO NOTHING",
    )
    .bind(wish.0)
    .bind(bottle.0)
    .execute(db)
    .await?;
    Ok(saved.rows_affected() == 1)
}

/// Read the linked bottle, or `None` when the wish has no conversion record.
pub(crate) async fn get(
    db: &mut SqliteConnection,
    wish: WishId,
) -> Result<Option<BottleId>, sqlx::Error> {
    let bottle = sqlx::query_scalar::<_, [u8; 16]>(
        "SELECT bottle_id FROM wishlist_conversion WHERE wish_id = ?",
    )
    .bind(wish.0)
    .fetch_optional(db)
    .await?;
    Ok(bottle.map(BottleId))
}

#[cfg(test)]
mod tests {
    use super::{get, insert};
    use crate::domain::{BottleId, WishId};
    use sqlx::{Connection, SqliteConnection};

    const FIRST_WISH: WishId = WishId([1; 16]);
    const SECOND_WISH: WishId = WishId([2; 16]);
    const FIRST_BOTTLE: BottleId = BottleId([3; 16]);
    const SECOND_BOTTLE: BottleId = BottleId([4; 16]);

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        // Exercise the schema 9 link contract independently of the migration runner.
        sqlx::raw_sql(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE wishlist (id BLOB PRIMARY KEY) STRICT;
             CREATE TABLE bottle (id BLOB PRIMARY KEY) STRICT;
             CREATE TABLE wishlist_conversion (
                 wish_id BLOB PRIMARY KEY REFERENCES wishlist(id),
                 bottle_id BLOB NOT NULL UNIQUE REFERENCES bottle(id)
             ) STRICT;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO wishlist (id) VALUES (?), (?)")
            .bind(FIRST_WISH.0)
            .bind(SECOND_WISH.0)
            .execute(&mut db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO bottle (id) VALUES (?), (?)")
            .bind(FIRST_BOTTLE.0)
            .bind(SECOND_BOTTLE.0)
            .execute(&mut db)
            .await
            .unwrap();
        db
    }

    #[tokio::test]
    async fn rejects_reused_wish_or_bottle_without_overwriting() {
        let mut db = database().await;
        assert_eq!(get(&mut db, FIRST_WISH).await.unwrap(), None);
        assert!(insert(&mut db, FIRST_WISH, FIRST_BOTTLE).await.unwrap());
        assert!(!insert(&mut db, FIRST_WISH, SECOND_BOTTLE).await.unwrap());
        assert!(!insert(&mut db, SECOND_WISH, FIRST_BOTTLE).await.unwrap());
        assert!(!insert(&mut db, FIRST_WISH, FIRST_BOTTLE).await.unwrap());
        assert_eq!(get(&mut db, FIRST_WISH).await.unwrap(), Some(FIRST_BOTTLE));
        assert_eq!(get(&mut db, SECOND_WISH).await.unwrap(), None);
        assert!(insert(&mut db, SECOND_WISH, SECOND_BOTTLE).await.unwrap());
        assert_eq!(
            get(&mut db, SECOND_WISH).await.unwrap(),
            Some(SECOND_BOTTLE)
        );
    }

    #[tokio::test]
    async fn propagates_foreign_key_errors_for_both_parents() {
        let mut db = database().await;
        for (wish, bottle) in [
            (WishId([5; 16]), FIRST_BOTTLE),
            (FIRST_WISH, BottleId([6; 16])),
        ] {
            let error = insert(&mut db, wish, bottle).await.unwrap_err();
            assert!(
                error
                    .as_database_error()
                    .unwrap()
                    .is_foreign_key_violation()
            );
        }
    }

    #[tokio::test]
    async fn caller_can_roll_back_conversion_and_retry() {
        let mut db = database().await;
        let mut tx = db.begin().await.unwrap();
        assert!(insert(&mut tx, FIRST_WISH, FIRST_BOTTLE).await.unwrap());
        assert_eq!(get(&mut tx, FIRST_WISH).await.unwrap(), Some(FIRST_BOTTLE));
        tx.rollback().await.unwrap();

        assert_eq!(get(&mut db, FIRST_WISH).await.unwrap(), None);
        let mut tx = db.begin().await.unwrap();
        assert!(insert(&mut tx, FIRST_WISH, FIRST_BOTTLE).await.unwrap());
        tx.commit().await.unwrap();
        assert_eq!(get(&mut db, FIRST_WISH).await.unwrap(), Some(FIRST_BOTTLE));
    }
}
