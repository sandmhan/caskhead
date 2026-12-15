//! Private library operations. Adapters must authorize the owner before use.

use super::InventoryError;
use crate::{
    domain::{
        Bottle, BottleId,
        infinity::{InfinityBottle, InfinityError, InfinityId, LedgerEntry, Source},
        valid_text,
    },
    storage::{bottles, infinity_read, infinity_write},
};
use sqlx::{SqliteConnection, SqlitePool};

/// A rejected operation or unavailable stored blend.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Missing records, stale revisions, invalid fields or storage failures.
    #[error(transparent)]
    Inventory(#[from] InventoryError),
    /// An addition or withdrawal would violate the blend's limits.
    #[error(transparent)]
    Blend(#[from] InfinityError),
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        InventoryError::from(error).into()
    }
}

/// One private, committed snapshot. Mutating its in-memory contents does not save anything.
#[derive(Debug)]
pub struct Snapshot {
    /// Container label.
    pub name: String,
    /// Version to supply on the next change.
    pub revision: i64,
    /// Exact remaining volume, weighted strength and composition in ledger order.
    pub blend: InfinityBottle<Source>,
}

/// An explicit change to a reviewed infinity bottle.
#[derive(Debug, Clone, Copy)]
pub enum Change {
    /// Transfer liquid from an opened, unarchived physical bottle with known strength.
    Add {
        /// Physical bottle, not a shared release.
        source: BottleId,
        /// Reviewed physical bottle revision.
        bottle_revision: i64,
        /// Reviewed revision of that bottle's release, for label and strength.
        release_revision: i64,
        /// Whole milliliters transferred.
        volume_ml: u32,
    },
    /// Remove liquid from the blend without crediting any inventory bottle.
    Withdraw {
        /// Whole milliliters withdrawn.
        volume_ml: u32,
    },
}

/// Save an empty container at revision 1 under a fresh caller-supplied UUID.
/// Reusing an ID never overwrites a container. Names are nonblank, NUL-free and
/// at most 512 UTF-8 bytes; capacity must be positive.
pub async fn create(
    pool: &SqlitePool,
    id: InfinityId,
    name: &str,
    capacity_ml: u32,
) -> Result<Snapshot, Error> {
    if !valid_text(name, 512) {
        return Err(InventoryError::Invalid("name").into());
    }
    let blend = InfinityBottle::new(capacity_ml)?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    match infinity_write::create(&mut tx, id.0, name, capacity_ml).await {
        Err(error)
            if error
                .as_database_error()
                .is_some_and(|e| e.is_unique_violation()) =>
        {
            return Err(InventoryError::Conflict.into());
        }
        result => result?,
    }
    tx.commit().await?;
    Ok(Snapshot {
        name: name.into(),
        revision: 1,
        blend,
    })
}

/// Load one container and replay its entire ledger from one SQLite snapshot.
/// Changes to live inventory labels and strength do not alter its composition.
pub async fn load(pool: &SqlitePool, id: InfinityId) -> Result<Snapshot, Error> {
    let mut tx = pool.begin().await?;
    let stored = read(&mut tx, id).await?;
    tx.commit().await?;
    Ok(stored)
}

/// Apply a revision-checked change to the blend. Replays and validates under
/// the same writer reservation as the append. A linked addition commits the
/// source pour, its bottle history and the ledger entry together, or none of
/// them. A retired release does not lock its active physical bottles.
pub async fn change(
    pool: &SqlitePool,
    id: InfinityId,
    revision: i64,
    change: Change,
) -> Result<Snapshot, Error> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let mut stored = read(&mut tx, id).await?;
    if stored.revision != revision {
        return Err(InventoryError::Conflict.into());
    }
    let next_revision = revision
        .checked_add(1)
        .ok_or_else(|| sqlx::Error::Protocol("infinity revision exhausted".into()))?;
    let (entry, source) = match change {
        Change::Add {
            source,
            bottle_revision,
            release_revision,
            volume_ml,
        } => {
            let (entry, bottle) = prepare_addition(
                &mut tx,
                source,
                bottle_revision,
                release_revision,
                volume_ml,
            )
            .await?;
            (entry, Some(bottle))
        }
        Change::Withdraw { volume_ml } => (LedgerEntry::Withdraw { volume_ml }, None),
    };
    stored.blend.apply(entry.clone())?;
    if let Some(source) = source
        && !bottles::save(&mut tx, &source, Some(source.revision)).await?
    {
        return Err(InventoryError::Conflict.into());
    }
    if !infinity_write::append(&mut tx, id.0, revision, &entry).await? {
        return Err(InventoryError::Conflict.into());
    }
    tx.commit().await?;
    stored.revision = next_revision;
    Ok(stored)
}

async fn read(db: &mut SqliteConnection, id: InfinityId) -> Result<Snapshot, Error> {
    let stored = infinity_read::read(db, id.0)
        .await?
        .ok_or(InventoryError::Missing)?;
    Ok(Snapshot {
        name: stored.name,
        revision: stored.revision,
        blend: stored.blend,
    })
}

async fn prepare_addition(
    db: &mut SqliteConnection,
    id: BottleId,
    bottle_revision: i64,
    release_revision: i64,
    volume_ml: u32,
) -> Result<(LedgerEntry<Source>, Bottle), Error> {
    let mut bottle = bottles::get(db, id).await?.ok_or(InventoryError::Missing)?;
    if bottle.revision != bottle_revision {
        return Err(InventoryError::Conflict.into());
    }
    if bottle.archived {
        return Err(InventoryError::Archived.into());
    }
    let release = super::load(db, bottle.release_id).await?;
    if release.revision != release_revision {
        return Err(InventoryError::Conflict.into());
    }
    let abv_bp = release
        .details
        .abv_bp
        .ok_or(InventoryError::Invalid("source ABV"))?;
    let name = release.details.name;
    if !valid_text(&name, 512) {
        return Err(InventoryError::Invalid("source name").into());
    }
    bottle
        .contents
        .pour(volume_ml)
        .map_err(InventoryError::from)?;
    Ok((
        LedgerEntry::Add {
            source: Source { bottle: id, name },
            volume_ml,
            abv_bp,
        },
        bottle,
    ))
}
