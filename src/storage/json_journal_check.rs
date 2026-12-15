use super::{JsonCheck, JsonCheckError};
use crate::domain::{
    BottleId, Price, Rating, ReleaseId, TastingDraft, WishPriority, WishTarget, WishlistDraft,
};
use sqlx::{Row, SqliteConnection, sqlite::SqliteRow};
use tokio_stream::StreamExt;

/// Validate journal data after insertion, before committing the checked import
/// transaction. Structural constraints and timestamp checks belong to the
/// importer. This pass never normalizes stored text or changes relationships.
pub(crate) async fn validate(db: &mut SqliteConnection) -> JsonCheck<()> {
    validate_tastings(db).await?;
    validate_wishes(db).await?;

    // A catalog wish's release must still match its converted purchase: bottle
    // edits never change its release. A draft-name wish has no saved release ID,
    // and the release created at conversion may have been renamed since.
    let mismatched: bool = sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM main.wishlist_conversion AS c
             JOIN main.wishlist AS w ON w.id = c.wish_id
             JOIN main.bottle AS b ON b.id = c.bottle_id
             WHERE w.release_id IS NOT NULL AND w.release_id <> b.release_id
         )",
    )
    .fetch_one(db)
    .await?;
    if mismatched {
        return Err(invalid("wishlist conversion"));
    }
    Ok(())
}

async fn validate_tastings(db: &mut SqliteConnection) -> JsonCheck<()> {
    // Stream a single ordered join, retaining only one note and its capped tags.
    // No active-bottle filter: notes survive archiving.
    let mut rows = sqlx::query(
        "SELECT t.id, t.bottle_id, t.date, t.rating, t.nose, t.palate, t.finish, t.notes, tt.tag
         FROM main.tasting AS t LEFT JOIN main.tasting_tag AS tt ON tt.tasting_id = t.id
         ORDER BY t.id, tt.tag COLLATE BINARY",
    )
    .fetch(db);
    let mut current: Option<([u8; 16], BottleId, TastingDraft)> = None;
    while let Some(row) = rows.try_next().await? {
        let id = row.try_get::<[u8; 16], _>("id")?;
        if current.as_ref().is_none_or(|(active, ..)| *active != id) {
            if let Some((_, bottle, draft)) = current.take() {
                check_tasting(bottle, draft)?;
            }
            let draft = TastingDraft {
                date: row.try_get("date")?,
                rating: row
                    .try_get::<Option<i64>, _>("rating")?
                    .map(Rating::from_tenths)
                    .transpose()
                    .map_err(|_| invalid("tasting"))?,
                nose: row.try_get("nose")?,
                palate: row.try_get("palate")?,
                finish: row.try_get("finish")?,
                notes: row.try_get("notes")?,
                tags: Vec::new(),
            };
            current = Some((id, BottleId(row.try_get("bottle_id")?), draft));
        }
        if let Some((_, _, draft)) = &mut current
            && let Some(tag) = row.try_get::<Option<String>, _>("tag")?
        {
            if draft.tags.len() == 32 {
                return Err(invalid("tasting tags"));
            }
            draft.tags.push(tag);
        }
    }
    if let Some((_, bottle, draft)) = current {
        check_tasting(bottle, draft)?;
    }
    Ok(())
}

fn check_tasting(bottle: BottleId, draft: TastingDraft) -> JsonCheck<()> {
    let stored_tags = draft.tags.clone();
    let note = draft.for_bottle(bottle).map_err(|_| invalid("tasting"))?;
    // SQL's trim is weaker than domain normalization. Do not silently repair
    // Unicode whitespace or collapse tags that normalize to the same value.
    if note.details().tags != stored_tags {
        return Err(invalid("tasting tags"));
    }
    Ok(())
}

async fn validate_wishes(db: &mut SqliteConnection) -> JsonCheck<()> {
    let mut rows = sqlx::query(
        "SELECT w.id, w.release_id, w.draft_name, w.priority, w.target_minor, w.currency,
                w.rarity, w.date, w.notes, l.position, l.link
         FROM main.wishlist AS w LEFT JOIN main.wishlist_link AS l ON l.wish_id = w.id
         ORDER BY w.id, l.position",
    )
    .fetch(db);
    let mut current: Option<([u8; 16], WishlistDraft)> = None;
    while let Some(row) = rows.try_next().await? {
        let id = row.try_get::<[u8; 16], _>("id")?;
        if current.as_ref().is_none_or(|(active, _)| *active != id) {
            if let Some((_, draft)) = current.take() {
                draft.validate().map_err(|_| invalid("wishlist entry"))?;
            }
            current = Some((id, decode_wish(&row)?));
        }
        if let Some((_, draft)) = &mut current
            && let Some(position) = row.try_get::<Option<i64>, _>("position")?
        {
            // Positions, not link text, identify entries. Duplicate text is
            // valid; a missing first or middle position is not.
            if usize::try_from(position).ok() != Some(draft.links.len()) || draft.links.len() == 16
            {
                return Err(invalid("wishlist link positions"));
            }
            draft.links.push(row.try_get("link")?);
        }
    }
    if let Some((_, draft)) = current {
        draft.validate().map_err(|_| invalid("wishlist entry"))?;
    }
    Ok(())
}

fn decode_wish(row: &SqliteRow) -> JsonCheck<WishlistDraft> {
    let target = match (row.try_get("release_id")?, row.try_get("draft_name")?) {
        (Some(id), None) => WishTarget::Release(ReleaseId(id)),
        (None, Some(name)) => WishTarget::DraftName(name),
        _ => return Err(invalid("wishlist target")),
    };
    let priority = match row.try_get::<&str, _>("priority")? {
        "low" => WishPriority::Low,
        "normal" => WishPriority::Normal,
        "high" => WishPriority::High,
        _ => return Err(invalid("wishlist priority")),
    };
    let target_price = match (row.try_get("target_minor")?, row.try_get("currency")?) {
        (Some(minor), Some(currency)) => Some(Price { minor, currency }),
        (None, None) => None,
        _ => return Err(invalid("wishlist price")),
    };
    Ok(WishlistDraft {
        target,
        priority,
        target_price,
        rarity: row.try_get("rarity")?,
        date: row.try_get("date")?,
        notes: row.try_get("notes")?,
        links: Vec::new(),
    })
}

fn invalid(entity: &'static str) -> JsonCheckError {
    JsonCheckError::Invalid(format!("invalid imported {entity}"))
}

#[cfg(test)]
mod tests {
    use super::validate;
    use sqlx::{Connection, SqliteConnection};

    async fn database() -> SqliteConnection {
        let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
        for &migration in super::super::MIGRATIONS {
            sqlx::raw_sql(migration).execute(&mut db).await.unwrap();
        }
        sqlx::raw_sql(
            "INSERT INTO release (id, name, archive_at) VALUES
                 (unhex(printf('%032x', 1)), 'Catalog release', CURRENT_TIMESTAMP),
                 (unhex(printf('%032x', 2)), 'Renamed draft release', NULL);
             INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, archive_at) VALUES
                 (unhex(printf('%032x', 3)), unhex(printf('%032x', 1)), 700, 700, 'sealed', CURRENT_TIMESTAMP),
                 (unhex(printf('%032x', 4)), unhex(printf('%032x', 2)), 700, 700, 'sealed', NULL),
                 (unhex(printf('%032x', 5)), unhex(printf('%032x', 2)), 700, 700, 'sealed', NULL);
             INSERT INTO tasting (id, bottle_id, date, rating, nose) VALUES
                 (unhex(printf('%032x', 6)), unhex(printf('%032x', 3)), '2024-02-29', 0, ' Oak '),
                 (unhex(printf('%032x', 7)), unhex(printf('%032x', 3)), '2024-02-29', NULL, NULL),
                 (unhex(printf('%032x', 10)), unhex(printf('%032x', 4)), '2024-03-01', NULL, NULL);
             INSERT INTO wishlist (id, release_id, draft_name, priority, target_minor, currency) VALUES
                 (unhex(printf('%032x', 8)), unhex(printf('%032x', 1)), NULL, 'high', 0, 'JPY'),
                 (unhex(printf('%032x', 9)), NULL, 'Original draft name', 'normal', NULL, NULL),
                 (unhex(printf('%032x', 11)), NULL, 'Unlinked draft', 'low', NULL, NULL);
             INSERT INTO wishlist_conversion (wish_id, bottle_id) VALUES
                 (unhex(printf('%032x', 8)), unhex(printf('%032x', 3))),
                 (unhex(printf('%032x', 9)), unhex(printf('%032x', 4)));
             INSERT INTO wishlist_link (wish_id, position, link) VALUES
                 (unhex(printf('%032x', 8)), 1, 'https://example.test/é'),
                 (unhex(printf('%032x', 8)), 0, 'https://example.test/é'),
                 (unhex(printf('%032x', 9)), 0, 'http://example.test/');
             INSERT INTO tasting_tag (tasting_id, tag) VALUES
                 (unhex(printf('%032x', 6)), 'épicé'),
                 (unhex(printf('%032x', 6)), 'oak'),
                 (unhex(printf('%032x', 7)), 'fruit');",
        )
        .execute(&mut db)
        .await
        .unwrap();
        db
    }

    #[tokio::test]
    async fn accepts_archived_references_and_exact_group_limits() {
        let mut db = database().await;
        let mut tx = db.begin().await.unwrap();
        sqlx::raw_sql(
            "WITH RECURSIVE tags(n) AS (VALUES(1) UNION ALL SELECT n + 1 FROM tags WHERE n < 30)
             INSERT INTO tasting_tag SELECT unhex(printf('%032x', 6)), printf('tag%02d', n) FROM tags;
             WITH RECURSIVE links(n) AS (VALUES(2) UNION ALL SELECT n + 1 FROM links WHERE n < 15)
             INSERT INTO wishlist_link SELECT unhex(printf('%032x', 8)), n, 'https://example.test/é' FROM links;",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        validate(&mut tx).await.unwrap();

        // The 33rd tag is legal SQL, but exceeds the domain's per-note limit.
        sqlx::query("INSERT INTO tasting_tag VALUES (unhex(printf('%032x', 6)), 'extra')")
            .execute(&mut *tx)
            .await
            .unwrap();
        assert!(validate(&mut tx).await.is_err());
    }

    #[tokio::test]
    async fn rejects_schema_valid_journal_corruption() {
        let mut db = database().await;
        // Each mutation is accepted by the real schema. Run the checks inside
        // that same transaction and roll back before trying the next one.
        for corruption in [
            "UPDATE tasting SET nose = char(8195) WHERE date = '2024-03-01'",
            "UPDATE tasting_tag SET tag = 'fruit' || char(8195) WHERE tag = 'fruit'",
            "UPDATE wishlist SET draft_name = char(8195) WHERE priority = 'low'",
            "UPDATE wishlist SET currency = 'XXX' WHERE target_minor = 0",
            "UPDATE wishlist_link SET link = 'https://user@example.test' WHERE position = 1",
            "UPDATE wishlist_link SET position = 2 WHERE position = 1",
            "DELETE FROM wishlist_link WHERE wish_id = unhex(printf('%032x', 8)) AND position = 0",
            "UPDATE wishlist_conversion SET bottle_id = unhex(printf('%032x', 5))
             WHERE wish_id = unhex(printf('%032x', 8))",
        ] {
            let mut tx = db.begin().await.unwrap();
            sqlx::query(corruption).execute(&mut *tx).await.unwrap();
            assert!(
                matches!(
                    validate(&mut tx).await,
                    Err(super::JsonCheckError::Invalid(_))
                ),
                "accepted {corruption}",
            );
            tx.rollback().await.unwrap();
        }
        validate(&mut db).await.unwrap();
    }
}
