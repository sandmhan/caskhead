//! Explicit offline catalog mappings. These operations never edit inventory.

use std::num::NonZeroU32;

use crate::domain::{
    Barcode, ReleaseId,
    catalog_matches::{CatalogChoice, CatalogLookup, CatalogMapping, match_catalog},
};
use sqlx::SqlitePool;

const MAX_CHOICES: usize = 256;

/// Failures from saving or looking up a barcode mapping.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The selected release is missing, retired or no longer at the requested revision.
    #[error("select a current active release")]
    ReleaseNotActive,
    /// The complete set of active choices exceeds the lookup limit.
    #[error("barcode has more than 256 active catalog choices")]
    TooManyChoices,
    /// A stored package volume is not a positive `u32`.
    #[error("stored barcode package volume is invalid")]
    InvalidPackageVolume,
    /// SQLite could not complete the operation.
    #[error("barcode storage operation failed")]
    Database(#[from] sqlx::Error),
}

/// Save a confirmed mapping for an active release. Repeating the same
/// GTIN-14, release and package size is a no-op, even for another symbology.
/// Other release or size choices are kept. No release or bottle is changed.
/// For a selection reviewed earlier, use [`save_mapping_at_revision`] instead.
pub async fn save_mapping(pool: &SqlitePool, mapping: &CatalogMapping) -> Result<(), Error> {
    save(pool, mapping, None).await
}

/// Save only if the active release still matches the revision shown at review.
/// Even an existing mapping returns [`Error::ReleaseNotActive`] on a stale selection.
pub async fn save_mapping_at_revision(
    pool: &SqlitePool,
    mapping: &CatalogMapping,
    revision: i64,
) -> Result<(), Error> {
    save(pool, mapping, Some(revision)).await
}

async fn save(
    pool: &SqlitePool,
    mapping: &CatalogMapping,
    expected: Option<i64>,
) -> Result<(), Error> {
    // Hold the writer reservation across the release check and the insert.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let current: i64 =
        sqlx::query_scalar("SELECT revision FROM release WHERE id = ? AND archive_at IS NULL")
            .bind(mapping.choice.release_id.0)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::ReleaseNotActive)?;
    if expected.is_some_and(|revision| revision != current) {
        return Err(Error::ReleaseNotActive);
    }

    sqlx::query(
        "INSERT INTO barcode (gtin14, release_id, package_ml) VALUES (?, ?, ?)
         ON CONFLICT(gtin14, release_id, package_ml) DO NOTHING",
    )
    .bind(mapping.barcode.gtin14())
    .bind(mapping.choice.release_id.0)
    .bind(i64::from(mapping.choice.package_ml.get()))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Look up a validated scan without writing anything. Only active releases
/// from one database read are considered. If there are more than 256 choices,
/// return [`Error::TooManyChoices`] instead of classifying a partial result.
/// The result always borrows the actual scan, not the saved representation.
pub async fn lookup<'a>(
    pool: &SqlitePool,
    scanned: &'a Barcode,
) -> Result<CatalogLookup<'a>, Error> {
    let rows = sqlx::query_as::<_, ([u8; 16], i64)>(
        "SELECT b.release_id, b.package_ml FROM barcode AS b
         JOIN release AS r ON r.id = b.release_id
         WHERE b.gtin14 = ? AND r.archive_at IS NULL
         LIMIT ?",
    )
    .bind(scanned.gtin14())
    .bind((MAX_CHOICES + 1) as i64)
    .fetch_all(pool)
    .await?;
    if rows.len() > MAX_CHOICES {
        return Err(Error::TooManyChoices);
    }

    let mut mappings = Vec::with_capacity(rows.len());
    for (id, volume) in rows {
        let package_ml = u32::try_from(volume)
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or(Error::InvalidPackageVolume)?;
        mappings.push(CatalogMapping {
            // The database stores only GTIN-14. Each row was selected by the
            // exact scan key, so no saved original representation is needed.
            barcode: scanned.clone(),
            choice: CatalogChoice {
                release_id: ReleaseId(id),
                package_ml,
            },
        });
    }
    Ok(match_catalog(scanned, &mappings))
}
