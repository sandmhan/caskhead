//! Read-only, owner-dashboard insights derived from recorded volumes and ratings.
use super::RecentEntry;
use crate::domain::{BottleId, valid_text};
use sqlx::{SqliteConnection, query_as};

pub(crate) const LOW_ML: u32 = 75;
pub(crate) const LOW_LIMIT: i64 = 5;
pub(crate) const MIN_RATING_TENTHS: u8 = 80;

const LOW_BOTTLES: &str = "SELECT b.id,
        CASE WHEN octet_length(r.name) <= 512 THEN r.name END,
        b.remaining_ml, COUNT(*) OVER ()
    FROM bottle b JOIN release r ON r.id = b.release_id
    WHERE b.archive_at IS NULL AND b.status = 'opened' AND b.remaining_ml BETWEEN 1 AND ?
    ORDER BY b.remaining_ml, b.id LIMIT ?";

const SUGGESTION: &str = "SELECT b.id,
        CASE WHEN octet_length(r.name) <= 512 THEN r.name END,
        MAX(t.rating)
    FROM bottle b JOIN release r ON r.id = b.release_id JOIN tasting t ON t.bottle_id = b.id
    WHERE b.archive_at IS NULL AND b.status = 'opened' AND t.rating >= ?
    GROUP BY b.id ORDER BY MAX(t.rating) DESC, b.id LIMIT 1";

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CollectionInsights {
    pub(crate) low_count: i64,
    pub(crate) low_bottles: Vec<LowBottle>,
    pub(crate) suggestion: Option<Suggestion>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LowBottle {
    pub(crate) bottle: RecentEntry,
    pub(crate) remaining_ml: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Suggestion {
    pub(crate) bottle: RecentEntry,
    pub(crate) rating_tenths: u8,
}

/// Read dashboard-only projections on the same connection as the analytics snapshot.
pub(super) async fn read(db: &mut SqliteConnection) -> sqlx::Result<CollectionInsights> {
    let rows = query_as::<_, ([u8; 16], Option<String>, u32, i64)>(LOW_BOTTLES)
        .bind(i64::from(LOW_ML))
        .bind(LOW_LIMIT)
        .fetch_all(&mut *db)
        .await?;
    let low_count = rows.first().map_or(0, |row| row.3);
    let low_bottles = rows
        .into_iter()
        .map(|(id, name, remaining_ml, _)| {
            Ok(LowBottle {
                bottle: bottle(id, name)?,
                remaining_ml,
            })
        })
        .collect::<sqlx::Result<_>>()?;
    let suggestion = match query_as::<_, ([u8; 16], Option<String>, u8)>(SUGGESTION)
        .bind(i64::from(MIN_RATING_TENTHS))
        .fetch_optional(db)
        .await?
    {
        Some((id, name, rating_tenths)) => Some(Suggestion {
            bottle: bottle(id, name)?,
            rating_tenths,
        }),
        None => None,
    };
    Ok(CollectionInsights {
        low_count,
        low_bottles,
        suggestion,
    })
}

fn bottle(id: [u8; 16], name: Option<String>) -> sqlx::Result<RecentEntry> {
    let name = name
        .filter(|s| valid_text(s, 512))
        .ok_or_else(|| sqlx::Error::Protocol("invalid stored release name".into()))?;
    Ok(RecentEntry {
        bottle_id: BottleId(id),
        name,
    })
}
