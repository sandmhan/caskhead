use crate::domain::{
    BottleId, Price, ReleaseId, WishId, WishPriority, WishTarget, WishlistDraft, valid_text,
};
use sqlx::{QueryBuilder, Row, Sqlite, SqliteConnection, sqlite::SqliteRow};
use std::collections::BTreeMap;

pub(crate) const PAGE_SIZE: usize = 10;

/// A saved wish and its current catalog and conversion state.
pub(crate) struct WishRow {
    pub id: WishId,
    pub draft: WishlistDraft,
    /// Current name, brand, revision and retirement state, for catalog wishes only.
    pub release: Option<(String, Option<String>, i64, bool)>,
    /// The converted bottle, even if it has since been archived.
    pub bottle: Option<BottleId>,
}

// Bound values before SQLx materializes them. Invalid sentinels, not NULL,
// preserve the distinction between corrupt data and an absent optional field.
const DRAFT_COLUMNS: &str = "
    CASE WHEN w.release_id IS NULL OR (typeof(w.release_id) = 'blob' AND octet_length(w.release_id) = 16) THEN w.release_id ELSE X'' END AS release_id,
    CASE WHEN w.draft_name IS NULL OR (typeof(w.draft_name) = 'text' AND octet_length(w.draft_name) <= 512) THEN w.draft_name ELSE '' END AS draft_name,
    CASE WHEN typeof(w.priority) = 'text' AND octet_length(w.priority) <= 6 THEN w.priority ELSE '' END AS priority,
    CASE WHEN typeof(w.target_minor) IN ('null', 'integer') THEN w.target_minor ELSE -1 END AS target_minor,
    CASE WHEN w.currency IS NULL OR (typeof(w.currency) = 'text' AND octet_length(w.currency) <= 3) THEN w.currency ELSE '' END AS currency,
    CASE WHEN w.rarity IS NULL OR (typeof(w.rarity) = 'text' AND octet_length(w.rarity) <= 512) THEN w.rarity ELSE '' END AS rarity,
    CASE WHEN w.date IS NULL OR (typeof(w.date) = 'text' AND octet_length(w.date) <= 10) THEN w.date ELSE '' END AS date,
    CASE WHEN w.notes IS NULL OR (typeof(w.notes) = 'text' AND octet_length(w.notes) <= 16384) THEN w.notes ELSE '' END AS notes";
const PAGE_COLUMNS: &str = "
    CASE WHEN typeof(w.id) = 'blob' AND octet_length(w.id) = 16 THEN w.id ELSE X'' END AS id,
    CASE WHEN typeof(r.name) = 'text' AND octet_length(r.name) <= 512 THEN r.name ELSE '' END AS release_name,
    CASE WHEN r.brand IS NULL OR (typeof(r.brand) = 'text' AND octet_length(r.brand) <= 512) THEN r.brand ELSE '' END AS release_brand,
    CASE WHEN typeof(r.revision) = 'integer' THEN r.revision ELSE 0 END AS release_revision,
    r.archive_at IS NOT NULL AS retired,
    CASE WHEN c.wish_id IS NULL THEN NULL
         WHEN b.id IS NOT NULL AND typeof(c.bottle_id) = 'blob' AND octet_length(c.bottle_id) = 16 THEN c.bottle_id
         ELSE X'' END AS bottle_id";
const LINK_SELECT: &str = "SELECT wish_id,
    CASE WHEN typeof(position) = 'integer' THEN position ELSE -1 END AS link_position,
    CASE WHEN typeof(link) = 'text' AND octet_length(link) <= 2048 THEN link ELSE '' END AS link
    FROM wishlist_link WHERE wish_id = ";

type StoredLinks = Vec<(i64, String)>;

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
    let mut sql = QueryBuilder::<Sqlite>::new("SELECT ");
    sql.push(DRAFT_COLUMNS)
        .push(" FROM wishlist AS w WHERE w.id = ")
        .push_bind(id.0);
    let Some(row) = sql.build().fetch_optional(&mut *db).await? else {
        return Ok(None);
    };
    let mut links = load_links(db, &[id.0]).await?;
    decode_draft(&row, links.remove(&id.0).unwrap_or_default()).map(Some)
}

/// Read the newest ten wishes plus one lookahead in the caller's read
/// transaction. Both retired targets and fulfilled wishes remain visible.
/// The exclusive cursor returns `None` if missing, or `Some` of an empty
/// vector when present but nothing is older.
pub(crate) async fn page(
    db: &mut SqliteConnection,
    before: Option<WishId>,
) -> Result<Option<Vec<WishRow>>, sqlx::Error> {
    let mut sql = QueryBuilder::<Sqlite>::new("SELECT ");
    sql.push(DRAFT_COLUMNS)
        .push(", ")
        .push(PAGE_COLUMNS)
        .push(" FROM (SELECT id, created_at FROM wishlist");
    if let Some(cursor) = before {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM wishlist WHERE id = ?)")
            .bind(cursor.0)
            .fetch_one(&mut *db)
            .await?;
        if !exists {
            return Ok(None);
        }
        sql.push(" WHERE (created_at, id) < (SELECT created_at, id FROM wishlist WHERE id = ")
            .push_bind(cursor.0)
            .push(")");
    }
    // Sort only keys before loading wish data and related metadata. Compare
    // creation timestamps in SQLite without decoding or returning them.
    sql.push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind((PAGE_SIZE + 1) as i64)
        .push(
            ") AS p JOIN wishlist AS w ON w.id = p.id
             LEFT JOIN release AS r ON r.id = w.release_id
             LEFT JOIN wishlist_conversion AS c ON c.wish_id = w.id
             LEFT JOIN bottle AS b ON b.id = c.bottle_id
             ORDER BY p.created_at DESC, p.id DESC",
        );
    let rows = sql.build().fetch_all(&mut *db).await?;
    let ids = rows
        .iter()
        .map(|row| row.try_get::<[u8; 16], _>("id"))
        .collect::<Result<Vec<_>, _>>()?;
    let mut links = load_links(db, &ids).await?;
    rows.into_iter()
        .zip(ids)
        .map(|(row, id)| {
            let draft = decode_draft(&row, links.remove(&id).unwrap_or_default())?;
            let release = if matches!(draft.target, WishTarget::Release(_)) {
                let name: String = row.try_get("release_name")?;
                let brand: Option<String> = row.try_get("release_brand")?;
                let revision: i64 = row.try_get("release_revision")?;
                if !valid_text(&name, 512)
                    || brand.as_deref().is_some_and(|v| !valid_text(v, 512))
                    || revision <= 0
                {
                    return Err(invalid_stored_wish());
                }
                Some((name, brand, revision, row.try_get("retired")?))
            } else {
                None
            };
            Ok(WishRow {
                id: WishId(id),
                draft,
                release,
                bottle: row
                    .try_get::<Option<[u8; 16]>, _>("bottle_id")?
                    .map(BottleId),
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

async fn load_links(
    db: &mut SqliteConnection,
    ids: &[[u8; 16]],
) -> Result<BTreeMap<[u8; 16], StoredLinks>, sqlx::Error> {
    let mut links = BTreeMap::<_, StoredLinks>::new();
    if ids.is_empty() {
        return Ok(links);
    }
    // One indexed range per wish in a single statement. Read one extra link
    // per wish so validation rejects overflow instead of truncating it.
    let mut sql = QueryBuilder::<Sqlite>::new("");
    let mut parts = sql.separated(" UNION ALL ");
    for id in ids {
        parts
            .push("SELECT * FROM (")
            .push_unseparated(LINK_SELECT)
            .push_bind_unseparated(*id)
            .push_unseparated(" ORDER BY position LIMIT 17)");
    }
    sql.push(" ORDER BY wish_id, link_position");
    for (id, position, link) in sql
        .build_query_as::<([u8; 16], i64, String)>()
        .fetch_all(db)
        .await?
    {
        links.entry(id).or_default().push((position, link));
    }
    Ok(links)
}

fn decode_draft(row: &SqliteRow, stored_links: StoredLinks) -> Result<WishlistDraft, sqlx::Error> {
    let target = match (row.try_get("release_id")?, row.try_get("draft_name")?) {
        (Some(id), None) => WishTarget::Release(ReleaseId(id)),
        (None, Some(name)) => WishTarget::DraftName(name),
        _ => return Err(invalid_stored_wish()),
    };
    let priority = match row.try_get::<&str, _>("priority")? {
        "low" => WishPriority::Low,
        "normal" => WishPriority::Normal,
        "high" => WishPriority::High,
        _ => return Err(invalid_stored_wish()),
    };
    let target_price = match (row.try_get("target_minor")?, row.try_get("currency")?) {
        (Some(minor), Some(currency)) => Some(Price { minor, currency }),
        (None, None) => None,
        _ => return Err(invalid_stored_wish()),
    };

    // Positions are contiguous and zero-based; repeated text is preserved.
    let mut links = Vec::with_capacity(stored_links.len());
    for (expected, (position, link)) in (0_i64..).zip(stored_links) {
        if position != expected {
            return Err(invalid_stored_wish());
        }
        links.push(link);
    }
    let draft = WishlistDraft {
        target,
        priority,
        target_price,
        rarity: row.try_get("rarity")?,
        date: row.try_get("date")?,
        notes: row.try_get("notes")?,
        links,
    };
    draft.validate().map_err(|_| invalid_stored_wish())?;
    Ok(draft)
}

fn invalid_stored_wish() -> sqlx::Error {
    sqlx::Error::Protocol("invalid stored wishlist entry".into())
}

#[cfg(test)]
mod tests {
    use super::{get, insert, page};
    use crate::domain::{
        BottleId, Price, ReleaseId, WishId, WishPriority, WishTarget, WishlistDraft,
    };
    use sqlx::{Connection, SqliteConnection};

    const WISH: WishId = WishId([1; 16]);
    const RELEASE: ReleaseId = ReleaseId([2; 16]);

    // Exercise the storage contract without requiring migration registration.
    // Omit value CHECKs to allow malformed rows to reach the reader.
    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE release (
                id BLOB PRIMARY KEY, name TEXT NOT NULL DEFAULT 'Sample', brand TEXT,
                revision INTEGER NOT NULL DEFAULT 1, archive_at TEXT
             ) STRICT;
             CREATE TABLE bottle (id BLOB PRIMARY KEY, archive_at TEXT) STRICT;
             CREATE TABLE wishlist (
                id BLOB PRIMARY KEY, release_id BLOB REFERENCES release(id), draft_name TEXT,
                priority TEXT NOT NULL, target_minor INTEGER, currency TEXT,
                rarity TEXT, date TEXT, notes TEXT, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             ) STRICT;
             CREATE TABLE wishlist_link (
                wish_id BLOB NOT NULL REFERENCES wishlist(id), position INTEGER NOT NULL,
                link TEXT NOT NULL, PRIMARY KEY (wish_id, position)
             ) STRICT;
             CREATE TABLE wishlist_conversion (
                wish_id BLOB PRIMARY KEY REFERENCES wishlist(id),
                bottle_id BLOB NOT NULL UNIQUE REFERENCES bottle(id)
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
            assert!(page(&mut tx, None).await.is_err(), "{corruption}");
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
        assert!(page(&mut tx, None).await.is_err());
        let first = "https://example.test/z";
        add_link(&mut tx, 0, first).await;
        assert_eq!(
            get(&mut tx, WISH).await.unwrap().unwrap().links,
            [first, url]
        );

        for bad in ["not a URL".to_owned(), url.to_owned() + &"é".repeat(1014)] {
            add_link(&mut tx, 2, &bad).await;
            assert!(get(&mut tx, WISH).await.is_err());
            assert!(page(&mut tx, None).await.is_err());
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
        assert!(page(&mut tx, None).await.is_err());
        tx.rollback().await.unwrap();
    }

    #[tokio::test]
    async fn pages_by_creation_then_id_with_exclusive_ties_and_one_lookahead() {
        let mut db = database().await;
        let mut tx = db.begin().await.unwrap();
        assert!(page(&mut tx, None).await.unwrap().unwrap().is_empty());
        assert!(page(&mut tx, Some(WISH)).await.unwrap().is_none());
        // Higher IDs usually win, except that 1 is newer and 14 is older.
        let ids = |range: std::ops::RangeInclusive<u8>| range.map(|n| WishId([n; 16]));
        for id in ids(1..=14) {
            assert!(insert(&mut tx, id, &named()).await.unwrap());
            let created_at = match id.0[0] {
                1 => "2025-05-03 00:00:00",
                14 => "2025-05-01 00:00:00",
                _ => "2025-05-02 00:00:00",
            };
            sqlx::query("UPDATE wishlist SET created_at = ? WHERE id = ?")
                .bind(created_at)
                .bind(id.0)
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        let first = page(&mut tx, None).await.unwrap().unwrap();
        assert_eq!(
            first.iter().map(|row| row.id).collect::<Vec<_>>(),
            std::iter::once(WISH)
                .chain(ids(4..=13).rev())
                .collect::<Vec<_>>()
        );
        let older = page(&mut tx, Some(first[9].id)).await.unwrap().unwrap();
        assert_eq!(
            older.iter().map(|row| row.id).collect::<Vec<_>>(),
            ids(2..=4).rev().chain(ids(14..=14)).collect::<Vec<_>>()
        );
        assert!(
            page(&mut tx, Some(older[3].id))
                .await
                .unwrap()
                .unwrap()
                .is_empty()
        );
        assert!(
            page(&mut tx, Some(WishId([99; 16])))
                .await
                .unwrap()
                .is_none()
        );
        tx.commit().await.unwrap();
    }

    #[tokio::test]
    async fn pages_both_targets_with_current_retired_release_and_archived_conversion() {
        let mut db = database().await;
        let mut tx = db.begin().await.unwrap();
        let catalog_id = WishId([4; 16]);
        let catalog = WishlistDraft {
            target: WishTarget::Release(RELEASE),
            priority: WishPriority::High,
            target_price: Some(Price {
                minor: 0,
                currency: "USD".into(),
            }),
            links: [
                "https://example.test/z",
                "https://example.test/a",
                "https://example.test/z",
            ]
            .map(str::to_owned)
            .into(),
            ..named()
        };
        let named = WishlistDraft {
            links: vec!["http://example.test/draft".into()],
            ..named()
        };
        assert!(insert(&mut tx, catalog_id, &catalog).await.unwrap());
        assert!(insert(&mut tx, WISH, &named).await.unwrap());
        sqlx::query(
            "UPDATE release SET name = 'Renamed', brand = 'Current brand', revision = 7,
                     archive_at = CURRENT_TIMESTAMP WHERE id = ?",
        )
        .bind(RELEASE.0)
        .execute(&mut *tx)
        .await
        .unwrap();
        let bottle = BottleId([5; 16]);
        sqlx::query("INSERT INTO bottle (id, archive_at) VALUES (?, CURRENT_TIMESTAMP)")
            .bind(bottle.0)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("INSERT INTO wishlist_conversion (wish_id, bottle_id) VALUES (?, ?)")
            .bind(WISH.0)
            .bind(bottle.0)
            .execute(&mut *tx)
            .await
            .unwrap();
        let rows = page(&mut tx, None).await.unwrap().unwrap();
        assert_eq!(rows.len(), 2);
        let catalog_row = rows.iter().find(|row| row.id == catalog_id).unwrap();
        assert_eq!(catalog_row.draft, catalog);
        assert_eq!(
            catalog_row.release,
            Some(("Renamed".into(), Some("Current brand".into()), 7, true))
        );
        assert_eq!(catalog_row.bottle, None);
        let named_row = rows.iter().find(|row| row.id == WISH).unwrap();
        assert_eq!(named_row.draft, named);
        assert_eq!(named_row.release, None);
        assert_eq!(named_row.bottle, Some(bottle));
        tx.commit().await.unwrap();
    }

    #[tokio::test]
    async fn rejects_malformed_page_metadata_and_lookahead() {
        let mut db = database().await;
        let catalog = WishlistDraft {
            target: WishTarget::Release(RELEASE),
            ..named()
        };
        for corruption in [
            "UPDATE wishlist SET id = X'01'",
            "UPDATE release SET name = '   '",
            "UPDATE release SET brand = hex(zeroblob(257))",
            "UPDATE release SET revision = 0",
            "INSERT INTO bottle (id) VALUES (X'01');
             INSERT INTO wishlist_conversion SELECT id, X'01' FROM wishlist",
        ] {
            let mut tx = db.begin().await.unwrap();
            assert!(insert(&mut tx, WISH, &catalog).await.unwrap());
            sqlx::raw_sql(corruption).execute(&mut *tx).await.unwrap();
            assert!(page(&mut tx, None).await.is_err(), "{corruption}");
            tx.rollback().await.unwrap();
        }

        let mut tx = db.begin().await.unwrap();
        for n in 1..=12 {
            assert!(insert(&mut tx, WishId([n; 16]), &named()).await.unwrap());
        }
        sqlx::query("UPDATE wishlist SET created_at = '2025-05-02 00:00:00'")
            .execute(&mut *tx)
            .await
            .unwrap();
        // ID 1 is beyond the lookahead; ID 2 is the eleventh result.
        sqlx::query("UPDATE wishlist SET priority = 'urgent' WHERE id = ?")
            .bind(WISH.0)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert_eq!(page(&mut tx, None).await.unwrap().unwrap().len(), 11);
        add_link_for(&mut tx, WishId([2; 16]), 1, "https://example.test/gap").await;
        assert!(page(&mut tx, None).await.is_err());
        tx.rollback().await.unwrap();
    }

    async fn add_link(db: &mut SqliteConnection, position: i64, link: &str) {
        add_link_for(db, WISH, position, link).await;
    }

    async fn add_link_for(db: &mut SqliteConnection, id: WishId, position: i64, link: &str) {
        sqlx::query("INSERT INTO wishlist_link (wish_id, position, link) VALUES (?, ?, ?)")
            .bind(id.0)
            .bind(position)
            .bind(link)
            .execute(db)
            .await
            .unwrap();
    }
}
