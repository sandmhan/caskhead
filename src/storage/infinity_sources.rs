//! Opened bottles eligible for a transfer, including both reviewed revisions.
use super::infinity_pages::PAGE_SIZE;
use crate::domain::valid_text;
use sqlx::SqliteConnection;

pub(crate) struct Choice {
    pub id: [u8; 16],
    pub bottle_revision: i64,
    pub release_revision: i64,
    pub name: String,
    pub location: Option<String>,
    pub abv_bp: u16,
    pub remaining_ml: u32,
}

type Row = ([u8; 16], i64, i64, String, Option<String>, u16, u32);

pub(crate) async fn choices(db: &mut SqliteConnection, page: u32) -> sqlx::Result<Vec<Choice>> {
    let offset = page
        .checked_sub(1)
        .ok_or_else(|| sqlx::Error::InvalidArgument("invalid source page".into()))?;
    // Retiring a release doesn't archive its individual bottles. Never drop a known zero ABV.
    sqlx::query_as::<_, Row>(
        "SELECT b.id, b.revision, r.revision,
             CASE WHEN octet_length(r.name) <= 512 THEN r.name ELSE '' END,
             CASE WHEN b.location IS NULL OR octet_length(b.location) <= 512 THEN b.location ELSE '' END,
             r.abv_bp, b.remaining_ml
         FROM bottle b JOIN release r ON r.id = b.release_id
         WHERE b.status='opened' AND b.archive_at IS NULL AND b.remaining_ml > 0 AND r.abv_bp IS NOT NULL
         ORDER BY r.name COLLATE NOCASE, b.id LIMIT ? OFFSET ?",
    )
    .bind((PAGE_SIZE + 1) as i64)
    .bind(i64::from(offset) * PAGE_SIZE as i64)
    .fetch_all(db).await?.into_iter().map(|(id,bottle_revision,release_revision,name,location,abv_bp,remaining_ml)| {
        if !valid_text(&name,512) || location.as_deref().is_some_and(|s| !valid_text(s,512)) || abv_bp>10000 || bottle_revision<1 || release_revision<1 {
            return Err(sqlx::Error::Protocol("invalid transfer source".into()));
        }
        Ok(Choice{id,bottle_revision,release_revision,name,location,abv_bp,remaining_ml})
    }).collect()
}
