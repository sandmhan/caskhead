use super::InventoryError;
use crate::{
    domain::{BottleId, TastingId, TastingNote},
    storage::{bottles, tastings},
};
use sqlx::SqlitePool;

/// Save one validated note and its flavor tags for an existing, unarchived
/// physical bottle without updating its contents or history. A reused ID
/// conflicts rather than replacing a note; the date need not be unique.
/// Tastings are private. Only owner adapters should expose this operation.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, bottle: caskhead::domain::BottleId, uuid: [u8; 16]) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::{application::{add_tasting, tasting, InventoryError}, domain::{TastingDraft, TastingId}};
/// let note = TastingDraft { date: "2024-02-29".into(), ..Default::default() }
///     .for_bottle(bottle).map_err(InventoryError::Invalid)?;
/// let id = TastingId(uuid);
/// add_tasting(pool, id, note).await?;
/// assert_eq!(tasting(pool, id).await?.bottle_id(), bottle);
/// # Ok(())
/// # }
/// ```
pub async fn add_tasting(
    pool: &SqlitePool,
    id: TastingId,
    note: TastingNote,
) -> Result<(), InventoryError> {
    save(pool, id, note, None).await
}

/// Require the same bottle revision the owner reviewed on the collection page.
pub(crate) async fn add_tasting_at_revision(
    pool: &SqlitePool,
    id: TastingId,
    note: TastingNote,
    revision: i64,
) -> Result<(), InventoryError> {
    save(pool, id, note, Some(revision)).await
}

async fn save(
    pool: &SqlitePool,
    id: TastingId,
    note: TastingNote,
    revision: Option<i64>,
) -> Result<(), InventoryError> {
    // Serialize the revision and archive checks and write against bottle changes.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let bottle = bottles::get(&mut tx, note.bottle_id())
        .await?
        .ok_or(InventoryError::Missing)?;
    if bottle.archived {
        return Err(InventoryError::Archived);
    }
    if revision.is_some_and(|expected| expected != bottle.revision) {
        return Err(InventoryError::Conflict);
    }
    if !tastings::insert(&mut tx, id, &note).await? {
        return Err(InventoryError::Conflict);
    }
    tx.commit().await?;
    Ok(())
}

/// Read a private note by ID, even after its bottle was archived. The note
/// and flavor tags are read in one snapshot. Only owner adapters should expose it.
pub async fn tasting(pool: &SqlitePool, id: TastingId) -> Result<TastingNote, InventoryError> {
    let mut tx = pool.begin().await?;
    let note = tastings::get(&mut tx, id)
        .await?
        .ok_or(InventoryError::Missing)?;
    tx.commit().await?;
    Ok(note)
}

pub(crate) struct TastingHistoryPage {
    pub(crate) notes: Vec<(TastingId, TastingNote)>,
    pub(crate) more: bool,
}

/// Read one private history page at the selected current bottle revision.
/// Archived bottles are readable. The bottle, cursor, notes and tags share
/// one snapshot; a cursor from another bottle is indistinguishable from one
/// that doesn't exist.
pub(crate) async fn tasting_history(
    pool: &SqlitePool,
    bottle: BottleId,
    revision: i64,
    before: Option<TastingId>,
) -> Result<TastingHistoryPage, InventoryError> {
    let mut tx = pool.begin().await?;
    let selected = bottles::get(&mut tx, bottle)
        .await?
        .ok_or(InventoryError::Missing)?;
    if selected.revision != revision {
        return Err(InventoryError::Conflict);
    }
    let mut notes = tastings::page(&mut tx, bottle, before)
        .await?
        .ok_or(InventoryError::Missing)?;
    tx.commit().await?;
    let more = notes.len() > tastings::HISTORY_PAGE_SIZE;
    notes.truncate(tastings::HISTORY_PAGE_SIZE);
    Ok(TastingHistoryPage { notes, more })
}
