use crate::domain::{Price, ReleaseId, WishId, WishPriority, WishTarget, WishlistDraft};
use sqlx::{QueryBuilder, Sqlite, SqliteConnection};

/// Insert a validated wish and its ordered links. A duplicate ID leaves the
/// existing wish unchanged and returns false. The caller resolves the release
/// and owns the write transaction, including rollback on error.
pub(crate) async fn insert(
    db: &mut SqliteConnection,
    id: WishId,
    draft: &WishlistDraft,
) -> Result<bool, sqlx::Error> {
    let (release_id, draft_name) = match &draft.target {
        WishTarget::Release(id) => (Some(id.0), None),
        WishTarget::DraftName(name) => (None, Some(name.as_str())),
    };
    let priority = match draft.priority {
        WishPriority::Low => "low",
        WishPriority::Normal => "normal",
        WishPriority::High => "high",
    };
    let saved = sqlx::query(
        "INSERT INTO wishlist (id, release_id, draft_name, priority, target_minor, currency, rarity, date, notes)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(id) DO NOTHING",
    )
    .bind(id.0)
    .bind(release_id)
    .bind(draft_name)
    .bind(priority)
    .bind(draft.target_price.as_ref().map(|price| price.minor))
    .bind(draft.target_price.as_ref().map(|price| price.currency.as_str()))
    .bind(draft.rarity.as_deref())
    .bind(draft.date.as_deref())
    .bind(draft.notes.as_deref())
    .execute(&mut *db)
    .await?;
    if saved.rows_affected() == 0 {
        return Ok(false);
    }

    if !draft.links.is_empty() {
        let mut sql =
            QueryBuilder::<Sqlite>::new("INSERT INTO wishlist_link (wish_id, position, link) ");
        sql.push_values((0_i64..).zip(&draft.links), |mut row, (position, link)| {
            row.push_bind(id.0).push_bind(position).push_bind(link);
        });
        sql.build().execute(db).await?;
    }
    Ok(true)
}

/// Read a wish and its ordered links in the caller's transaction. Only an
/// absent ID returns None; malformed stored data is an error.
pub(crate) async fn get(
    db: &mut SqliteConnection,
    id: WishId,
) -> Result<Option<WishlistDraft>, sqlx::Error> {
    type Stored = (
        Option<[u8; 16]>,
        Option<String>,
        String,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    // Bound byte lengths before SQLx materializes column values. Use invalid
    // sentinels rather than NULL so corruption never becomes an absent field.
    let row = sqlx::query_as::<_, Stored>(
        "SELECT CASE WHEN release_id IS NULL OR (typeof(release_id) = 'blob' AND octet_length(release_id) = 16) THEN release_id ELSE X'' END,
                CASE WHEN draft_name IS NULL OR (typeof(draft_name) = 'text' AND octet_length(draft_name) <= 512) THEN draft_name ELSE '' END,
                CASE WHEN typeof(priority) = 'text' AND octet_length(priority) <= 6 THEN priority ELSE '' END,
                CASE WHEN typeof(target_minor) IN ('null', 'integer') THEN target_minor ELSE -1 END,
                CASE WHEN currency IS NULL OR (typeof(currency) = 'text' AND octet_length(currency) <= 3) THEN currency ELSE '' END,
                CASE WHEN rarity IS NULL OR (typeof(rarity) = 'text' AND octet_length(rarity) <= 512) THEN rarity ELSE '' END,
                CASE WHEN date IS NULL OR (typeof(date) = 'text' AND octet_length(date) <= 10) THEN date ELSE '' END,
                CASE WHEN notes IS NULL OR (typeof(notes) = 'text' AND octet_length(notes) <= 16384) THEN notes ELSE '' END
         FROM wishlist WHERE id = ?",
    )
    .bind(id.0)
    .fetch_optional(&mut *db)
    .await?;
    let Some((release_id, draft_name, priority, target_minor, currency, rarity, date, notes)) = row
    else {
        return Ok(None);
    };
    let target = match (release_id, draft_name) {
        (Some(id), None) => WishTarget::Release(ReleaseId(id)),
        (None, Some(name)) => WishTarget::DraftName(name),
        _ => return Err(invalid_stored_wish()),
    };
    let priority = match priority.as_str() {
        "low" => WishPriority::Low,
        "normal" => WishPriority::Normal,
        "high" => WishPriority::High,
        _ => return Err(invalid_stored_wish()),
    };
    let target_price = match (target_minor, currency) {
        (Some(minor), Some(currency)) => Some(Price { minor, currency }),
        (None, None) => None,
        _ => return Err(invalid_stored_wish()),
    };

    // Read one extra row so overfull sets fail validation instead of silently
    // dropping links. Positions are contiguous and zero-based, not link IDs.
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT CASE WHEN typeof(position) = 'integer' THEN position ELSE -1 END,
                CASE WHEN typeof(link) = 'text' AND octet_length(link) <= 2048 THEN link ELSE '' END
         FROM wishlist_link WHERE wish_id = ? ORDER BY position LIMIT 17",
    )
    .bind(id.0)
    .fetch_all(db)
    .await?;
    let mut links = Vec::with_capacity(rows.len());
    for (expected, (position, link)) in (0_i64..).zip(rows) {
        if position != expected {
            return Err(invalid_stored_wish());
        }
        links.push(link);
    }
    let draft = WishlistDraft {
        target,
        priority,
        target_price,
        rarity,
        date,
        notes,
        links,
    };
    draft.validate().map_err(|_| invalid_stored_wish())?;
    Ok(Some(draft))
}

fn invalid_stored_wish() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored wishlist entry".into())
}

#[cfg(test)]
mod tests {
    use super::{get, insert};
    use crate::domain::{Price, ReleaseId, WishId, WishPriority, WishTarget, WishlistDraft};
    use sqlx::{Connection, SqliteConnection};

    const WISH: WishId = WishId([1; 16]);
    const RELEASE: ReleaseId = ReleaseId([2; 16]);

    // Exercise the storage contract without requiring migration registration.
    // Omit value CHECKs to allow malformed rows to reach the reader.
    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE release (id BLOB PRIMARY KEY) STRICT;
             CREATE TABLE wishlist (
                id BLOB PRIMARY KEY, release_id BLOB REFERENCES release(id), draft_name TEXT,
                priority TEXT NOT NULL, target_minor INTEGER, currency TEXT,
                rarity TEXT, date TEXT, notes TEXT
             ) STRICT;
             CREATE TABLE wishlist_link (
                wish_id BLOB NOT NULL REFERENCES wishlist(id), position INTEGER NOT NULL,
                link TEXT NOT NULL, PRIMARY KEY (wish_id, position)
             ) STRICT;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        for id in [&RELEASE.0[..], &[3; 15][..]] {
            sqlx::query("INSERT INTO release (id) VALUES (?)")
                .bind(id)
                .execute(&mut db)
                .await
                .unwrap();
        }
        db
    }

    fn named() -> WishlistDraft {
        WishlistDraft {
            target: WishTarget::DraftName("Sample rye".into()),
            priority: WishPriority::Normal,
            target_price: None,
            rarity: None,
            date: None,
            notes: None,
            links: Vec::new(),
        }
    }

    #[tokio::test]
    async fn round_trips_both_targets_and_duplicate_id_preserves_original() {
        let mut db = database().await;
        let named = named();
        let repeated = "https://example.test/z".to_owned();
        let max_link = format!("https://example.test/{}x", "é".repeat(1013));
        assert_eq!(max_link.len(), 2048);
        let linked = WishlistDraft {
            target: WishTarget::Release(RELEASE),
            priority: WishPriority::High,
            target_price: Some(Price {
                minor: 0,
                currency: "JPY".into(),
            }),
            rarity: Some("  Limited  ".into()),
            date: Some("2024-02-29".into()),
            notes: Some("Honey\n& oak".into()),
            links: [repeated.clone(), max_link, repeated]
                .into_iter()
                .cycle()
                .take(15)
                .chain(["http://example.test/a".to_owned()])
                .collect(),
        };
        assert_eq!(linked.validate(), Ok(()));
        let linked_id = WishId([4; 16]);
        let mut tx = db.begin().await.unwrap();
        assert_eq!(get(&mut tx, WISH).await.unwrap(), None);
        assert!(insert(&mut tx, WISH, &named).await.unwrap());
        assert!(insert(&mut tx, linked_id, &linked).await.unwrap());
        assert!(!insert(&mut tx, linked_id, &named).await.unwrap());
        assert!(!insert(&mut tx, WISH, &linked).await.unwrap());
        tx.commit().await.unwrap();

        let mut tx = db.begin().await.unwrap();
        assert_eq!(get(&mut tx, WISH).await.unwrap(), Some(named));
        assert_eq!(get(&mut tx, linked_id).await.unwrap(), Some(linked));
        tx.commit().await.unwrap();
    }

    #[tokio::test]
    async fn caller_can_roll_back_after_link_write_failure() {
        let mut db = database().await;
        sqlx::query(
            "CREATE TRIGGER reject_link BEFORE INSERT ON wishlist_link WHEN NEW.position = 1
             BEGIN SELECT RAISE(ABORT, 'test link rejection'); END",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let draft = WishlistDraft {
            links: vec![
                "https://example.test/a".into(),
                "https://example.test/b".into(),
            ],
            ..named()
        };
        let mut tx = db.begin().await.unwrap();
        assert!(insert(&mut tx, WISH, &draft).await.is_err());
        tx.rollback().await.unwrap();

        assert_eq!(get(&mut db, WISH).await.unwrap(), None);
        let children: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM wishlist_link")
            .fetch_one(&mut db)
            .await
            .unwrap();
        assert_eq!(children, 0);
    }

    #[tokio::test]
    async fn rejects_malformed_parent_without_treating_it_as_absent() {
        let mut db = database().await;
        for corruption in [
            "UPDATE wishlist SET draft_name = NULL",
            "UPDATE wishlist SET release_id = X'02020202020202020202020202020202'",
            "UPDATE wishlist SET draft_name = NULL, release_id = X'030303030303030303030303030303'",
            "UPDATE wishlist SET priority = 'urgent'",
            "UPDATE wishlist SET target_minor = 0",
            "UPDATE wishlist SET currency = 'USD'",
            "UPDATE wishlist SET target_minor = -1, currency = 'USD'",
            "UPDATE wishlist SET target_minor = 0, currency = 'XXX'",
            "UPDATE wishlist SET rarity = '   '",
            "UPDATE wishlist SET date = '2023-02-29'",
            "UPDATE wishlist SET notes = 'hidden' || char(0)",
            "UPDATE wishlist SET notes = hex(zeroblob(8193))",
            "UPDATE wishlist SET draft_name = CAST(X'FF' AS TEXT)",
        ] {
            let mut tx = db.begin().await.unwrap();
            assert!(insert(&mut tx, WISH, &named()).await.unwrap());
            sqlx::query(corruption).execute(&mut *tx).await.unwrap();
            assert!(get(&mut tx, WISH).await.is_err(), "{corruption}");
            tx.rollback().await.unwrap();
        }
    }

    #[tokio::test]
    async fn reads_links_by_position_and_rejects_gaps_overflow_and_bad_text() {
        let mut db = database().await;
        let mut tx = db.begin().await.unwrap();
        assert!(insert(&mut tx, WISH, &named()).await.unwrap());
        let url = "https://example.test/a";
        // Position zero is initially missing; the reader must not renumber.
        add_link(&mut tx, 1, url).await;
        assert!(get(&mut tx, WISH).await.is_err());
        let first = "https://example.test/z";
        add_link(&mut tx, 0, first).await;
        assert_eq!(
            get(&mut tx, WISH).await.unwrap().unwrap().links,
            [first, url]
        );

        for bad in ["not a URL".to_owned(), url.to_owned() + &"é".repeat(1014)] {
            add_link(&mut tx, 2, &bad).await;
            assert!(get(&mut tx, WISH).await.is_err());
            sqlx::query("DELETE FROM wishlist_link WHERE wish_id = ? AND position = 2")
                .bind(WISH.0)
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        for position in 2..16 {
            add_link(&mut tx, position, url).await;
        }
        assert_eq!(get(&mut tx, WISH).await.unwrap().unwrap().links.len(), 16);
        add_link(&mut tx, 16, url).await;
        assert!(get(&mut tx, WISH).await.is_err());
        tx.rollback().await.unwrap();
    }

    async fn add_link(db: &mut SqliteConnection, position: i64, link: &str) {
        sqlx::query("INSERT INTO wishlist_link (wish_id, position, link) VALUES (?, ?, ?)")
            .bind(WISH.0)
            .bind(position)
            .bind(link)
            .execute(db)
            .await
            .unwrap();
    }
}
