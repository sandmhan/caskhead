//! Private library operations. Adapters must authorize the owner before use.

use super::InventoryError;
use crate::{
    domain::{
        BottleId,
        collectible_set::{CollectibleSet, SetId},
    },
    storage::{set_read, set_write},
};
use sqlx::{SqliteConnection, SqlitePool};

/// Save a named set with 1–128 empty slots in input order at revision 1.
/// Names and labels are nonblank, NUL-free and at most 512 UTF-8 bytes.
/// Duplicate labels are allowed; reusing an ID never replaces the set.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, uuid: [u8; 16]) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::{application::sets, domain::collectible_set::SetId};
/// let set = sets::create(pool, SetId(uuid), "Single barrel series", &["First", "Second"]).await?;
/// assert_eq!((set.active_count, set.slot_count), (0, 2));
/// # Ok(())
/// # }
/// ```
pub async fn create(
    pool: &SqlitePool,
    id: SetId,
    name: &str,
    labels: &[&str],
) -> Result<CollectibleSet, InventoryError> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    match set_write::create(&mut tx, id.0, name, labels).await {
        Err(sqlx::Error::InvalidArgument(_)) => {
            return Err(InventoryError::Invalid("collectible set draft"));
        }
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
            return Err(InventoryError::Conflict);
        }
        result => result?,
    }
    let saved = read(&mut tx, id).await?;
    tx.commit().await?;
    Ok(saved)
}

/// Read a set by ID, including links to archived bottles. Completion is the
/// number of slots linked to currently unarchived physical bottles, regardless
/// of liquid remaining or release retirement. Missing or invalid sets are errors.
pub async fn load(pool: &SqlitePool, id: SetId) -> Result<CollectibleSet, InventoryError> {
    let mut db = pool.acquire().await?;
    read(&mut db, id).await
}

/// Link or replace a physical bottle using its reviewed revision, or pass
/// `None` to clear the one-based slot. The reviewed set revision is required.
/// A stale revision, missing or archived target, duplicate link within this
/// set, or unchanged slot is a conflict; reload before making another edit.
/// An archived old link can still be replaced or cleared.
///
/// On success the link and set revision commit together; no inventory is changed.
pub async fn change_link(
    pool: &SqlitePool,
    id: SetId,
    revision: i64,
    position: usize,
    link: Option<(BottleId, i64)>,
) -> Result<CollectibleSet, InventoryError> {
    update(pool, id, revision, position, link, None).await
}

/// The desktop displays the release label as well as the physical purchase.
/// Guard both revisions under the same writer lock as the set change.
pub(crate) async fn link_reviewed(
    pool: &SqlitePool,
    id: SetId,
    revision: i64,
    position: usize,
    bottle: BottleId,
    bottle_revision: i64,
    release_revision: i64,
) -> Result<CollectibleSet, InventoryError> {
    update(
        pool,
        id,
        revision,
        position,
        Some((bottle, bottle_revision)),
        Some(release_revision),
    )
    .await
}

async fn update(
    pool: &SqlitePool,
    id: SetId,
    revision: i64,
    position: usize,
    link: Option<(BottleId, i64)>,
    release_revision: Option<i64>,
) -> Result<CollectibleSet, InventoryError> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let current = read(&mut tx, id).await?;
    if current.revision != revision {
        return Err(InventoryError::Conflict);
    }
    if !(1..=current.slot_count).contains(&position) {
        return Err(InventoryError::Invalid("slot position"));
    }
    if let (Some((bottle, _)), Some(expected)) = (link, release_revision) {
        let actual: Option<i64> = sqlx::query_scalar(
            "SELECT r.revision FROM bottle b JOIN release r ON r.id=b.release_id WHERE b.id=?",
        )
        .bind(bottle.0)
        .fetch_optional(&mut *tx)
        .await?;
        if actual != Some(expected) {
            return Err(InventoryError::Conflict);
        }
    }
    if set_write::apply(&mut tx, id.0, revision, position, link)
        .await?
        .is_none()
    {
        return Err(InventoryError::Conflict);
    }
    let saved = read(&mut tx, id).await?;
    tx.commit().await?;
    Ok(saved)
}

async fn read(db: &mut SqliteConnection, id: SetId) -> Result<CollectibleSet, InventoryError> {
    set_read::read(db, id).await?.ok_or(InventoryError::Missing)
}
