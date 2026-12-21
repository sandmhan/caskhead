use super::InventoryError;
use crate::{
    domain::{
        Acquisition, Bottle, BottleContents, BottleId, BottleMetadata, BottleStatus,
        ReleaseDetails, ReleaseId, catalog_matches::CatalogMapping,
    },
    media::Photo,
    storage::{bottles, metadata, photos},
};
use sqlx::{Sqlite, SqliteConnection, SqlitePool, Transaction};

/// A single explicit change, applied to the caller's expected revision.
#[derive(Debug)]
pub enum BottleChange {
    /// Break the seal without consuming liquid.
    Open,
    /// Remove whole milliliters from an opened bottle.
    Pour(u32),
    /// Explicitly correct the recorded size, status and volume together.
    Correct(BottleContents),
    /// Replace purchase and location details, clearing omitted values.
    Acquisition(Acquisition),
    /// Replace all tags and custom fields together, retaining prior versions.
    Metadata(BottleMetadata),
    /// Retire a bottle while keeping all of its history.
    Archive,
    /// Return an archived bottle to active inventory.
    Restore,
}

async fn load(db: &mut SqliteConnection, id: BottleId) -> Result<Bottle, InventoryError> {
    bottles::get(db, id).await?.ok_or(InventoryError::Missing)
}

/// Load an individual bottle, even when it or its product is archived.
pub async fn bottle(pool: &SqlitePool, id: BottleId) -> Result<Bottle, InventoryError> {
    load(&mut *pool.acquire().await?, id).await
}

/// Read one exact bottle revision, including the current one. Missing versions
/// never fall back to the latest state. Historical prices and locations are
/// private; keep this lookup owner-only in adapters. This does not restore data.
pub async fn bottle_revision(
    pool: &SqlitePool,
    id: BottleId,
    revision: i64,
) -> Result<Bottle, InventoryError> {
    bottles::revision(&mut *pool.acquire().await?, id, revision)
        .await?
        .ok_or(InventoryError::Missing)
}

/// Load a replacement draft only for the selected live, active purchase.
/// Check the revision and look up its metadata in the same snapshot.
pub(crate) async fn editable_metadata(
    pool: &SqlitePool,
    id: BottleId,
    revision: i64,
) -> Result<BottleMetadata, InventoryError> {
    let mut tx = pool.begin().await?;
    let selected = load(&mut tx, id).await?;
    if selected.archived || selected.revision != revision {
        return Err(InventoryError::Conflict);
    }
    let labels = metadata::get(&mut tx, id, revision).await?;
    tx.commit().await?;
    Ok(labels)
}

/// Read private tags and custom fields for an exact bottle revision. Existing
/// revisions before the first metadata edit have an empty set. Owner only.
pub async fn bottle_metadata(
    pool: &SqlitePool,
    id: BottleId,
    revision: i64,
) -> Result<BottleMetadata, InventoryError> {
    let mut tx = pool.begin().await?;
    bottles::revision(&mut tx, id, revision)
        .await?
        .ok_or(InventoryError::Missing)?;
    let labels = metadata::get(&mut tx, id, revision).await?;
    tx.commit().await?;
    Ok(labels)
}

// Shared by purchase flows that already own the writer transaction.
pub(super) async fn insert(
    db: &mut SqliteConnection,
    id: BottleId,
    release_id: ReleaseId,
    contents: BottleContents,
    acquisition: Acquisition,
    expected_release: Option<i64>,
) -> Result<Bottle, InventoryError> {
    acquisition.validate().map_err(InventoryError::Invalid)?;
    let release = super::load(db, release_id).await?;
    if expected_release.is_some_and(|expected| expected != release.revision) {
        return Err(InventoryError::Conflict);
    }
    if release.archived {
        return Err(InventoryError::Archived);
    }
    let new = Bottle {
        id,
        release_id,
        contents,
        acquisition,
        revision: 1,
        archived: false,
    };
    if !bottles::save(db, &new, None).await? {
        return Err(InventoryError::Conflict);
    }
    Ok(new)
}

/// Save a new catalog entry and its first bottle in one transaction. Use
/// [`create_bottle`] instead when the release already exists. Allocate both
/// UUIDs once per draft: reuse of either ID returns [`InventoryError::Conflict`]
/// rather than attaching to or overwriting an existing record.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, release: caskhead::domain::ReleaseId, bottle: caskhead::domain::BottleId) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::{application::create_release_with_bottle, domain::*};
/// let draft = ReleaseDetails { name: "Example rye".into(), ..Default::default() };
/// let full = BottleContents::new(700, 700, BottleStatus::Sealed)?;
/// create_release_with_bottle(pool, release, &draft, bottle, full, Acquisition::default()).await?;
/// # Ok(()) }
/// ```
pub async fn create_release_with_bottle(
    pool: &SqlitePool,
    release_id: ReleaseId,
    details: &ReleaseDetails,
    id: BottleId,
    contents: BottleContents,
    acquisition: Acquisition,
) -> Result<Bottle, InventoryError> {
    let tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    create_release_with_bottle_in(tx, release_id, details, id, contents, acquisition).await
}

// File adapters pass a writer reservation that already checked the current schema.
pub(crate) async fn create_release_with_bottle_in(
    mut tx: Transaction<'_, Sqlite>,
    release_id: ReleaseId,
    details: &ReleaseDetails,
    id: BottleId,
    contents: BottleContents,
    acquisition: Acquisition,
) -> Result<Bottle, InventoryError> {
    super::save(&mut tx, release_id, details, None).await?;
    let new = insert(&mut tx, id, release_id, contents, acquisition, None).await?;
    tx.commit().await?;
    Ok(new)
}

/// Create a release and bottle and attach a validated PNG in one transaction.
/// The existing photo schema requires an attachment at revision two or later.
#[cfg(feature = "ocr")]
pub(crate) async fn create_release_with_bottle_photo(
    pool: &SqlitePool,
    release_id: ReleaseId,
    details: &ReleaseDetails,
    id: BottleId,
    contents: BottleContents,
    acquisition: Acquisition,
    photo: Photo,
) -> Result<Bottle, InventoryError> {
    let (image, photo) = photos::prepare(photo)
        .await
        .map_err(|_| InventoryError::PhotoStorage)?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    super::save(&mut tx, release_id, details, None).await?;
    let bottle = insert(&mut tx, id, release_id, contents, acquisition, None).await?;
    let saved = attach_photo(pool, &mut tx, &bottle, image, photo).await?;
    tx.commit().await?;
    Ok(saved)
}

/// Enter a bottle under a fresh caller-supplied UUID. Only active releases
/// accept new bottles. An ID collision never replaces a previous purchase.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, uuid: [u8; 16], release: caskhead::domain::ReleaseId) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::application::create_bottle;
/// use caskhead::domain::{Acquisition, BottleContents, BottleId, BottleStatus};
/// let full = BottleContents::new(750, 750, BottleStatus::Sealed)?;
/// create_bottle(pool, BottleId(uuid), release, full, Acquisition::default()).await?;
/// # Ok(()) }
/// ```
pub async fn create_bottle(
    pool: &SqlitePool,
    id: BottleId,
    release_id: ReleaseId,
    contents: BottleContents,
    acquisition: Acquisition,
) -> Result<Bottle, InventoryError> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let new = insert(&mut tx, id, release_id, contents, acquisition, None).await?;
    tx.commit().await?;
    Ok(new)
}

/// Add a new purchase to the exact release reviewed by the owner. Use the
/// version from the collection snapshot, not a fresh lookup at save time.
/// Checking it under the same writer reservation as the insert prevents a
/// concurrent catalog change from silently changing the selection.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, id: caskhead::domain::BottleId, item: &caskhead::domain::CollectionItem) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::{application::create_bottle_at_revision, domain::*};
/// let full = BottleContents::new(700, 700, BottleStatus::Sealed)?;
/// create_bottle_at_revision(pool, id, item.bottle.release_id, item.release_revision,
///                           full, Acquisition::default()).await?;
/// # Ok(()) }
/// ```
pub async fn create_bottle_at_revision(
    pool: &SqlitePool,
    id: BottleId,
    release_id: ReleaseId,
    revision: i64,
    contents: BottleContents,
    acquisition: Acquisition,
) -> Result<Bottle, InventoryError> {
    let tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    create_bottle_at_revision_in(tx, id, release_id, revision, contents, acquisition).await
}

pub(crate) async fn create_bottle_at_revision_in(
    mut tx: Transaction<'_, Sqlite>,
    id: BottleId,
    release_id: ReleaseId,
    revision: i64,
    contents: BottleContents,
    acquisition: Acquisition,
) -> Result<Bottle, InventoryError> {
    let new = insert(
        &mut tx,
        id,
        release_id,
        contents,
        acquisition,
        Some(revision),
    )
    .await?;
    tx.commit().await?;
    Ok(new)
}

/// Add a full, sealed bottle for the exact reviewed GTIN-14, release and
/// package size. The mapping and active release revision are checked under the
/// same writer reservation as the insert. No release or mapping is changed.
/// An absent mapping, stale release revision or reused bottle ID conflicts;
/// a matching revision on a retired release returns [`InventoryError::Archived`].
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, id: caskhead::domain::BottleId, choice: &caskhead::domain::catalog_matches::CatalogMapping, reviewed_revision: i64) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::{application::create_mapped_bottle, domain::Acquisition};
/// create_mapped_bottle(pool, id, choice, reviewed_revision, Acquisition::default()).await?;
/// # Ok(()) }
/// ```
pub async fn create_mapped_bottle(
    pool: &SqlitePool,
    id: BottleId,
    mapping: &CatalogMapping,
    revision: i64,
    acquisition: Acquisition,
) -> Result<Bottle, InventoryError> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let release_id = mapping.choice.release_id;
    let capacity = mapping.choice.package_ml.get();
    let mapped: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM barcode WHERE gtin14 = ? AND release_id = ? AND package_ml = ?)",
    )
    .bind(mapping.barcode.gtin14())
    .bind(release_id.0)
    .bind(i64::from(capacity))
    .fetch_one(&mut *tx)
    .await?;
    if !mapped {
        return Err(InventoryError::Conflict);
    }
    let contents = BottleContents::new(capacity, capacity, BottleStatus::Sealed)?;
    let new = insert(
        &mut tx,
        id,
        release_id,
        contents,
        acquisition,
        Some(revision),
    )
    .await?;
    tx.commit().await?;
    Ok(new)
}

async fn checked(
    db: &mut SqliteConnection,
    id: BottleId,
    revision: i64,
) -> Result<Bottle, InventoryError> {
    let current = load(db, id).await?;
    if current.revision != revision {
        return Err(InventoryError::Conflict);
    }
    Ok(current)
}

/// Set a private bottle photo, retaining earlier versions. Only accepts the
/// output of [`crate::media::PhotoProcessor`]. Use the returned revision for
/// subsequent edits. Never pass raw request bytes to storage.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, bottle: caskhead::domain::Bottle, photo: caskhead::media::Photo) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::application::{set_bottle_photo, bottle_photo};
/// let saved = set_bottle_photo(pool, bottle.id, bottle.revision, photo).await?;
/// assert!(bottle_photo(pool, saved.id, saved.revision).await?.is_some());
/// # Ok(()) }
/// ```
pub async fn set_bottle_photo(
    pool: &SqlitePool,
    id: BottleId,
    revision: i64,
    photo: Photo,
) -> Result<Bottle, InventoryError> {
    let (image, photo) = photos::prepare(photo)
        .await
        .map_err(|_| InventoryError::PhotoStorage)?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let current = checked(&mut tx, id, revision).await?;
    let saved = attach_photo(pool, &mut tx, &current, image, photo).await?;
    tx.commit().await?;
    Ok(saved)
}

async fn attach_photo(
    pool: &SqlitePool,
    db: &mut SqliteConnection,
    current: &Bottle,
    image: photos::Image,
    photo: Photo,
) -> Result<Bottle, InventoryError> {
    if current.archived {
        return Err(InventoryError::Archived);
    }
    if !bottles::save(db, current, Some(current.revision)).await? {
        return Err(InventoryError::Conflict);
    }
    let saved = load(db, current.id).await?;
    photos::append(db, &saved, &image, photo.dimensions()).await?;
    // The file must be durable before its reference becomes visible. A lost
    // commit acknowledgement is not proof of rollback: never unlink here.
    photos::write(pool, image, photo)
        .await
        .map_err(|_| InventoryError::PhotoStorage)?;
    Ok(saved)
}

/// Return verified private PNG bytes for an exact bottle revision, or `None`
/// if it had no photo. A missing or corrupt referenced file is an error.
pub async fn bottle_photo(
    pool: &SqlitePool,
    id: BottleId,
    revision: i64,
) -> Result<Option<Vec<u8>>, InventoryError> {
    let mut tx = pool.begin().await?;
    let bottle = bottles::revision(&mut tx, id, revision)
        .await?
        .ok_or(InventoryError::Missing)?;
    let image = photos::get(&mut tx, &bottle).await?;
    tx.commit().await?;
    match image {
        Some(image) => photos::read(pool, image)
            .await
            .map(Some)
            .map_err(|_| InventoryError::PhotoStorage),
        None => Ok(None),
    }
}

/// Add another sealed bottle of the same release and size. Supply a new ID
/// and acquisition; never copy consumption, price, location or history implicitly.
pub async fn duplicate_bottle(
    pool: &SqlitePool,
    source: BottleId,
    revision: i64,
    new_id: BottleId,
    acquisition: Acquisition,
) -> Result<Bottle, InventoryError> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let original = checked(&mut tx, source, revision).await?;
    if original.archived {
        return Err(InventoryError::Archived);
    }
    let capacity = original.contents.capacity_ml();
    let contents = BottleContents::new(capacity, capacity, BottleStatus::Sealed)?;
    let new = insert(
        &mut tx,
        new_id,
        original.release_id,
        contents,
        acquisition,
        None,
    )
    .await?;
    tx.commit().await?;
    Ok(new)
}

/// Apply one change atomically with history. Archiving the catalog entry does
/// not lock out changes to an already owned bottle. Restore the bottle itself
/// before editing if it has been archived.
pub async fn change_bottle(
    pool: &SqlitePool,
    id: BottleId,
    revision: i64,
    change: BottleChange,
) -> Result<Bottle, InventoryError> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let mut current = checked(&mut tx, id, revision).await?;
    let mut labels = None;
    match change {
        BottleChange::Restore if !current.archived => {
            return Err(InventoryError::Invalid("restore"));
        }
        BottleChange::Restore => current.archived = false,
        _ if current.archived => return Err(InventoryError::Archived),
        BottleChange::Open => current.contents.open()?,
        BottleChange::Pour(amount) => current.contents.pour(amount)?,
        BottleChange::Correct(contents) => current.contents = contents,
        BottleChange::Acquisition(details) => {
            details.validate().map_err(InventoryError::Invalid)?;
            current.acquisition = details;
        }
        BottleChange::Metadata(values) => labels = Some(values),
        BottleChange::Archive => current.archived = true,
    }
    if !bottles::save(&mut tx, &current, Some(revision)).await? {
        return Err(InventoryError::Conflict);
    }
    let saved = load(&mut tx, id).await?;
    if let Some(values) = labels {
        metadata::append(&mut tx, &saved, &values).await?;
    }
    tx.commit().await?;
    Ok(saved)
}
