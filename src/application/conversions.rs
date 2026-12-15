use super::{InventoryError, bottles};
use crate::{
    domain::{
        Acquisition, Bottle, BottleContents, BottleId, ReleaseDetails, ReleaseId, WishId,
        WishTarget,
    },
    storage::{conversions, wishlist},
};
use sqlx::{SqliteConnection, SqlitePool};

/// Confirmed catalog choice for converting a saved wish into a new purchase.
#[derive(Debug, Clone, Copy)]
pub enum ConversionTarget {
    /// Use the exact active release and revision reviewed for a catalog wish.
    Existing {
        /// The release already referenced by the wish.
        release_id: ReleaseId,
        /// The revision the caller reviewed.
        revision: i64,
    },
    /// Create a release from the exact name of a draft-name wish.
    New {
        /// Fresh caller-supplied ID; never attach to an existing release.
        release_id: ReleaseId,
    },
}

async fn target(db: &mut SqliteConnection, id: WishId) -> Result<WishTarget, InventoryError> {
    wishlist::get(db, id)
        .await?
        .map(|wish| wish.target)
        .ok_or(InventoryError::Missing)
}

/// Read the private conversion link in one snapshot. `None` means the wish
/// exists but has not been converted. Archiving the bottle does not unlink it.
/// An unknown wish returns [`InventoryError::Missing`]. Owner adapters only.
pub async fn converted_bottle(
    pool: &SqlitePool,
    id: WishId,
) -> Result<Option<BottleId>, InventoryError> {
    let mut tx = pool.begin().await?;
    target(&mut tx, id).await?;
    let bottle = conversions::get(&mut tx, id).await?;
    tx.commit().await?;
    Ok(bottle)
}

/// Save one new physical bottle and its wish link atomically. A catalog wish
/// requires the exact reviewed release and revision; a draft-name wish creates
/// a fresh release with only its original name. The wish is unchanged and its
/// target price, date, notes and links never populate the purchase.
///
/// Wrong targets, stale revisions, reused IDs and already converted wishes
/// return [`InventoryError::Conflict`]. If a save is uncertain, check
/// [`converted_bottle`] before trying again. Owner adapters only.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, id: caskhead::domain::WishId, release_id: caskhead::domain::ReleaseId, bottle_id: caskhead::domain::BottleId) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::{application::{ConversionTarget, convert_wish, converted_bottle}, domain::*};
/// let target = ConversionTarget::New { release_id }; // a draft-name wish
/// let full = BottleContents::new(700, 700, BottleStatus::Sealed)?;
/// convert_wish(pool, id, target, bottle_id, full, Acquisition::default()).await?;
/// assert_eq!(converted_bottle(pool, id).await?, Some(bottle_id));
/// # Ok(()) }
/// ```
pub async fn convert_wish(
    pool: &SqlitePool,
    wish_id: WishId,
    confirmed: ConversionTarget,
    bottle_id: BottleId,
    contents: BottleContents,
    acquisition: Acquisition,
) -> Result<Bottle, InventoryError> {
    // Reserve the writer before reading the wish and release. Competing saves
    // then see the winner's link rather than trying to upgrade a WAL snapshot.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let saved_target = target(&mut tx, wish_id).await?;
    if conversions::get(&mut tx, wish_id).await?.is_some() {
        return Err(InventoryError::Conflict);
    }
    let (release_id, expected_revision) = match (saved_target, confirmed) {
        (
            WishTarget::Release(saved),
            ConversionTarget::Existing {
                release_id,
                revision,
            },
        ) if saved == release_id => (release_id, Some(revision)),
        (WishTarget::DraftName(name), ConversionTarget::New { release_id }) => {
            let details = ReleaseDetails {
                name,
                ..Default::default()
            };
            super::save(&mut tx, release_id, &details, None).await?;
            (release_id, None)
        }
        _ => return Err(InventoryError::Conflict),
    };
    let bottle = bottles::insert(
        &mut tx,
        bottle_id,
        release_id,
        contents,
        acquisition,
        expected_revision,
    )
    .await?;
    if !conversions::insert(&mut tx, wish_id, bottle.id).await? {
        return Err(InventoryError::Conflict);
    }
    tx.commit().await?;
    Ok(bottle)
}
