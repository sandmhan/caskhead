use super::InventoryError;
use crate::{
    domain::{WishId, WishTarget, WishlistDraft},
    storage::wishlist,
};
use sqlx::SqlitePool;

/// Save a private wish and its inert references under a caller-supplied UUID.
/// A catalog target must exist and be active when saved; a draft name does not
/// create a release. Reusing an ID cannot overwrite a wish. Only owner adapters
/// should expose this operation.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, uuid: [u8; 16]) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::{application::{add_wish, wish}, domain::{WishId, WishPriority, WishTarget, WishlistDraft}};
/// let draft = WishlistDraft {
///     target: WishTarget::DraftName("Example rye".into()),
///     priority: WishPriority::Normal,
///     target_price: None,
///     rarity: None,
///     date: None,
///     notes: None,
///     links: Vec::new(),
/// };
/// let id = WishId(uuid);
/// add_wish(pool, id, draft.clone()).await?;
/// assert_eq!(wish(pool, id).await?, draft);
/// # Ok(())
/// # }
/// ```
pub async fn add_wish(
    pool: &SqlitePool,
    id: WishId,
    draft: WishlistDraft,
) -> Result<(), InventoryError> {
    draft.validate().map_err(InventoryError::Invalid)?;
    // Reserve the writer before checking the release so retirement cannot
    // interleave with the parent and link inserts.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    if let WishTarget::Release(release_id) = &draft.target
        && super::load(&mut tx, *release_id).await?.archived
    {
        return Err(InventoryError::Archived);
    }
    if !wishlist::insert(&mut tx, id, &draft).await? {
        return Err(InventoryError::Conflict);
    }
    tx.commit().await?;
    Ok(())
}

/// Read a private wish and its ordered references in one snapshot, even if its
/// target release was later retired. Only owner adapters should expose it.
pub async fn wish(pool: &SqlitePool, id: WishId) -> Result<WishlistDraft, InventoryError> {
    let mut tx = pool.begin().await?;
    let draft = wishlist::get(&mut tx, id)
        .await?
        .ok_or(InventoryError::Missing)?;
    tx.commit().await?;
    Ok(draft)
}

pub(crate) struct WishPage {
    pub(crate) wishes: Vec<wishlist::WishRow>,
    pub(crate) more: bool,
}

/// Read one owner-only page. The cursor, wishes, references and current
/// release and conversion state all come from the same SQLite snapshot.
pub(crate) async fn wish_page(
    pool: &SqlitePool,
    before: Option<WishId>,
) -> Result<WishPage, InventoryError> {
    let mut tx = pool.begin().await?;
    let mut wishes = wishlist::page(&mut tx, before)
        .await?
        .ok_or(InventoryError::Missing)?;
    tx.commit().await?;
    let more = wishes.len() > wishlist::PAGE_SIZE;
    wishes.truncate(wishlist::PAGE_SIZE);
    Ok(WishPage { wishes, more })
}
