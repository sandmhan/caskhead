/// Private, read-only collection analytics for owner adapters.
pub mod analytics;
mod bottles;
mod conversions;
mod csv_columns;
mod csv_import;
mod csv_preview;
mod csv_records;
mod csv_row;
mod export;
/// Host-authorized library draws, saved flights, anonymous scoring and reveal.
pub mod flights;
/// Owner-authorized library commands for private infinity ledgers.
pub mod infinity;
mod json_export;
mod json_import;
pub mod pairing;
pub mod phone_credentials;
/// Owner-authorized library operations for private collectible sets.
pub mod sets;
mod tastings;
mod wishlist;
#[cfg(feature = "ocr")]
pub(crate) use bottles::create_release_with_bottle_photo;
pub use bottles::{
    BottleChange, bottle, bottle_metadata, bottle_photo, bottle_revision, change_bottle,
    create_bottle, create_bottle_at_revision, create_mapped_bottle, create_release_with_bottle,
    duplicate_bottle, set_bottle_photo,
};
pub(crate) use bottles::{
    create_bottle_at_revision_in, create_release_with_bottle_in, editable_metadata,
};
pub use conversions::{ConversionTarget, convert_wish, converted_bottle};
pub(crate) use csv_import::import_current_csv;
pub use csv_import::{CsvDuplicatePolicy, CsvImport, CsvImportError, import_csv};
pub(crate) use csv_preview::parse as parse_upload;
pub use csv_preview::{
    CsvPreview, CsvPreviewError, CsvPreviewIssue, CsvPreviewIssueKind, preview_csv,
};
pub(crate) use csv_records::MAX_INPUT_BYTES as MAX_CSV_INPUT_BYTES;
pub use export::{CsvError, CsvMode, export_csv};
pub(crate) use export::{export_csv_counted, uuid};
pub use json_export::{JsonExportError, export_json};
pub use json_import::{JsonImportError, import_json};
pub use tastings::{add_tasting, tasting};
pub(crate) use tastings::{add_tasting_at_revision, tasting_history};
pub use wishlist::{add_wish, wish};
pub(crate) use wishlist::{add_wish_at_revision, wish_page};

use crate::{
    domain::{CollectionPage, CollectionQuery, ContentsError, Release, ReleaseDetails, ReleaseId},
    storage::catalog,
};
use sqlx::{SqliteConnection, SqlitePool};

/// Shared inventory failures. Only field names, not submitted values, are displayed.
#[derive(Debug, thiserror::Error)]
pub enum InventoryError {
    /// Unknown identifier.
    #[error("record not found")]
    Missing,
    /// A create reused an ID or an edit used an outdated version.
    #[error("record changed; reload before trying again")]
    Conflict,
    /// Archived records cannot be edited.
    #[error("restore this record first")]
    Archived,
    /// A draft field, reference or state transition was rejected.
    #[error("invalid {0}")]
    Invalid(&'static str),
    /// A physical transition or amount was invalid.
    #[error(transparent)]
    Contents(#[from] ContentsError),
    /// Could not safely save or verify the private file.
    #[error("photo storage operation failed")]
    PhotoStorage,
    /// Storage failed. Keep details out of responses.
    #[error("inventory storage operation failed")]
    Storage(#[from] sqlx::Error),
}

/// List current bottles for the owner only. Text matches ignore ASCII case;
/// other characters match literally. Nonempty filters must be nonblank, NUL-free
/// and at most 512 UTF-8 bytes (64 for tags). Changes between requests can shift page boundaries.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::{application::collection, domain::{BottleStatus, CollectionQuery}};
/// let query = CollectionQuery { status: Some(BottleStatus::Opened), ..Default::default() };
/// let page = collection(pool, &query).await?;
/// assert!(page.items.len() <= usize::from(query.page_size));
/// # Ok(()) }
/// ```
pub async fn collection(
    pool: &SqlitePool,
    query: &CollectionQuery,
) -> Result<CollectionPage, InventoryError> {
    query.validate().map_err(InventoryError::Invalid)?;
    Ok(crate::storage::bottles::collection(pool, query).await?)
}

/// Catalog actions never delete a release or change a bottle's own state.
#[derive(Debug)]
pub enum ReleaseChange<'a> {
    /// Replace all descriptive fields, including omitted values.
    Edit(&'a ReleaseDetails),
    /// Retire the product from active use.
    Archive,
    /// Reactivate a retired product.
    Restore,
}

async fn load(db: &mut SqliteConnection, id: ReleaseId) -> Result<Release, InventoryError> {
    catalog::get(db, id).await?.ok_or(InventoryError::Missing)
}

/// Retrieve a shared release by UUID, including an archived one.
pub async fn release(pool: &SqlitePool, id: ReleaseId) -> Result<Release, InventoryError> {
    load(&mut *pool.acquire().await?, id).await
}

async fn save(
    db: &mut SqliteConnection,
    id: ReleaseId,
    details: &ReleaseDetails,
    expected: Option<i64>,
) -> Result<(), InventoryError> {
    details.validate().map_err(InventoryError::Invalid)?;
    match catalog::save(db, id, details, expected).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(InventoryError::Conflict),
        Err(sqlx::Error::Database(e)) if e.is_foreign_key_violation() => {
            Err(InventoryError::Invalid("distillery_id"))
        }
        Err(e) => Err(e.into()),
    }
}

/// Create a product under a fresh caller-supplied UUID. Replaying that ID
/// reports a conflict rather than adding a second product or replacing data.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, uuid: [u8; 16]) -> Result<(), caskhead::application::InventoryError> {
/// use caskhead::{application::create_release, domain::{ReleaseDetails, ReleaseId}};
/// let draft = ReleaseDetails { name: "Example rye".into(), ..Default::default() };
/// let saved = create_release(pool, ReleaseId(uuid), &draft).await?;
/// assert_eq!(saved.revision, 1);
/// # Ok(()) }
/// ```
pub async fn create_release(
    pool: &SqlitePool,
    id: ReleaseId,
    details: &ReleaseDetails,
) -> Result<Release, InventoryError> {
    let mut tx = pool.begin().await?;
    save(&mut tx, id, details, None).await?;
    let created = load(&mut tx, id).await?;
    tx.commit().await?;
    Ok(created)
}

// One snapshot for both the form values and the number of affected purchases.
pub(crate) async fn shared_release(
    pool: &SqlitePool,
    id: ReleaseId,
    revision: i64,
) -> Result<(Release, i64), InventoryError> {
    let mut tx = pool.begin().await?;
    let current = load(&mut tx, id).await?;
    if current.revision != revision {
        return Err(InventoryError::Conflict);
    }
    let purchases = catalog::purchases(&mut tx, id).await?;
    tx.commit().await?;
    Ok((current, purchases))
}

pub(crate) async fn change_shared_release(
    pool: &SqlitePool,
    id: ReleaseId,
    revision: i64,
    purchases: i64,
    change: ReleaseChange<'_>,
) -> Result<(), InventoryError> {
    // New purchases do not advance the release revision. Reserve the writer
    // before checking impact so another purchase cannot slip in before save.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let current = load(&mut tx, id).await?;
    if current.revision != revision || catalog::purchases(&mut tx, id).await? != purchases {
        return Err(InventoryError::Conflict);
    }
    // The collection editor cannot reassign a distillery.
    let retained;
    let change = match change {
        ReleaseChange::Edit(details) => {
            retained = ReleaseDetails {
                distillery_id: current.details.distillery_id,
                ..details.clone()
            };
            ReleaseChange::Edit(&retained)
        }
        other => other,
    };
    apply_release(&mut tx, current, change).await?;
    tx.commit().await?;
    Ok(())
}

/// Change exactly the revision that the caller saw. Returns the committed state.
pub async fn change_release(
    pool: &SqlitePool,
    id: ReleaseId,
    revision: i64,
    change: ReleaseChange<'_>,
) -> Result<Release, InventoryError> {
    // Reserve the writer before reading; a competing writer then sees a stale
    // revision rather than failing to upgrade a WAL read snapshot.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let current = load(&mut tx, id).await?;
    if current.revision != revision {
        return Err(InventoryError::Conflict);
    }
    apply_release(&mut tx, current, change).await?;
    let saved = load(&mut tx, id).await?;
    tx.commit().await?;
    Ok(saved)
}

async fn apply_release(
    db: &mut SqliteConnection,
    current: Release,
    change: ReleaseChange<'_>,
) -> Result<(), InventoryError> {
    let Release { id, revision, .. } = current;
    match change {
        ReleaseChange::Restore if !current.archived => {
            return Err(InventoryError::Invalid("restore"));
        }
        ReleaseChange::Edit(_) | ReleaseChange::Archive if current.archived => {
            return Err(InventoryError::Archived);
        }
        ReleaseChange::Edit(details) => save(db, id, details, Some(revision)).await?,
        ReleaseChange::Archive | ReleaseChange::Restore => {
            if !catalog::set_archived(db, id, revision, !current.archived).await? {
                return Err(InventoryError::Conflict);
            }
        }
    }
    Ok(())
}
