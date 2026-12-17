//! Explicit offline catalog mappings. These operations never edit inventory.

use std::num::NonZeroU32;

use crate::domain::{
    Barcode, ReleaseId,
    catalog_matches::{CatalogChoice, CatalogLookup, CatalogMapping, match_catalog},
};
use sqlx::SqlitePool;

const MAX_CHOICES: usize = 256;

/// One catalog release and package size for a phone entry draft.
/// Contains no bottle data or notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryChoice {
    /// Stable identity of the matching release.
    pub release_id: ReleaseId,
    /// Release revision from the same snapshot as the name and brand.
    pub revision: i64,
    /// Current release name.
    pub name: String,
    /// Current brand, if known.
    pub brand: Option<String>,
    /// Package capacity in whole milliliters, never zero.
    pub package_ml: NonZeroU32,
}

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

/// Check one normalized GTIN-14, release ID and package size without writing.
/// A stored mapping is a match even if its release is retired. This reports
/// existence, not whether the mapping is available for entry or how it was saved.
pub(crate) async fn mapping_exists(
    pool: &SqlitePool,
    mapping: &CatalogMapping,
) -> Result<bool, Error> {
    let matched = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (
            SELECT 1 FROM barcode WHERE gtin14 = ? AND release_id = ? AND package_ml = ?
        )",
    )
    .bind(mapping.barcode.gtin14())
    .bind(mapping.choice.release_id.0)
    .bind(i64::from(mapping.choice.package_ml.get()))
    .fetch_one(pool)
    .await?;
    Ok(matched)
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
        mappings.push(CatalogMapping {
            // The database stores only GTIN-14. Each row was selected by the
            // exact scan key, so no saved original representation is needed.
            barcode: scanned.clone(),
            choice: CatalogChoice {
                release_id: ReleaseId(id),
                package_ml: package_volume(volume)?,
            },
        });
    }
    Ok(match_catalog(scanned, &mappings))
}

/// Read active choices for the scan's exact GTIN-14 from one SQLite snapshot.
/// An empty list means no match. Choices sort by release ID bytes, then by
/// ascending package volume. More than 256 choices returns
/// [`Error::TooManyChoices`], never a partial list. This does not save anything.
pub async fn entry_choices(
    pool: &SqlitePool,
    scanned: &Barcode,
) -> Result<Vec<EntryChoice>, Error> {
    let rows = sqlx::query_as::<_, ([u8; 16], i64, String, Option<String>, i64)>(
        "SELECT b.release_id, r.revision, r.name, r.brand, b.package_ml
         FROM barcode AS b JOIN release AS r ON r.id = b.release_id
         WHERE b.gtin14 = ? AND r.archive_at IS NULL
         ORDER BY b.release_id, b.package_ml
         LIMIT ?",
    )
    .bind(scanned.gtin14())
    .bind((MAX_CHOICES + 1) as i64)
    .fetch_all(pool)
    .await?;
    if rows.len() > MAX_CHOICES {
        return Err(Error::TooManyChoices);
    }

    rows.into_iter()
        .map(|(id, revision, name, brand, volume)| {
            Ok(EntryChoice {
                release_id: ReleaseId(id),
                revision,
                name,
                brand,
                package_ml: package_volume(volume)?,
            })
        })
        .collect()
}

fn package_volume(volume: i64) -> Result<NonZeroU32, Error> {
    u32::try_from(volume)
        .ok()
        .and_then(NonZeroU32::new)
        .ok_or(Error::InvalidPackageVolume)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Symbology;

    #[tokio::test]
    async fn mapping_exists_is_exact_and_includes_retired_releases() {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        let first = ReleaseId([1; 16]);
        let second = ReleaseId([2; 16]);
        for id in [first, second] {
            sqlx::query("INSERT INTO release (id, name) VALUES (?, 'Synthetic')")
                .bind(id.0)
                .execute(&pool)
                .await
                .unwrap();
        }
        let mut saved = CatalogMapping {
            barcode: Barcode::new(Symbology::UpcA, "012000003455").unwrap(),
            choice: CatalogChoice {
                release_id: first,
                package_ml: NonZeroU32::new(750).unwrap(),
            },
        };
        assert!(!mapping_exists(&pool, &saved).await.unwrap());
        save_mapping(&pool, &saved).await.unwrap();
        assert!(mapping_exists(&pool, &saved).await.unwrap());
        sqlx::query(
            "UPDATE release SET archive_at=CURRENT_TIMESTAMP, revision=revision+1 WHERE id = ?",
        )
        .bind(first.0)
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;

        // A read-only connection must work even after retirement and reopening.
        let pool = crate::storage::open_current_read_only(dir.path())
            .await
            .unwrap();
        saved.barcode = Barcode::new(Symbology::UpcE, "01234505").unwrap();
        assert!(
            entry_choices(&pool, &saved.barcode)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(mapping_exists(&pool, &saved).await.unwrap());
        let other_code = Barcode::new(Symbology::Ean8, "00000116").unwrap();
        for (barcode, release_id, ml) in [
            (other_code, first, 750),
            (saved.barcode.clone(), second, 750),
            (saved.barcode.clone(), first, 700),
            (saved.barcode.clone(), ReleaseId([3; 16]), 750),
        ] {
            let candidate = CatalogMapping {
                barcode,
                choice: CatalogChoice {
                    release_id,
                    package_ml: NonZeroU32::new(ml).unwrap(),
                },
            };
            assert!(!mapping_exists(&pool, &candidate).await.unwrap());
        }
        pool.close().await;
    }
}
