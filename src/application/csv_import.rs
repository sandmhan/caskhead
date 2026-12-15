use super::{CsvPreview, CsvPreviewError, CsvPreviewIssueKind, csv_preview};
use crate::storage::{begin_current_write, bottles, catalog, metadata};
use sqlx::{Sqlite, SqlitePool, Transaction};
use std::collections::{HashMap, hash_map::Entry};

/// Required decision about bottle IDs already in the collection (even archived).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsvDuplicatePolicy {
    /// Reject the whole file on an existing bottle.
    Reject,
    /// Leave each existing bottle untouched and ignore its entire row.
    /// Invalid fields and conflicts within the file still reject the import.
    Skip,
}

/// Counts returned only after commit. Each data record contributes exactly once.
#[derive(Debug, PartialEq, Eq)]
pub struct CsvImport {
    /// New active bottles, each at revision one.
    pub inserted: usize,
    /// Existing bottle IDs ignored under the explicit skip policy.
    pub skipped: usize,
}

/// No submitted fields, paths or database errors are included.
#[derive(Debug, thiserror::Error)]
pub enum CsvImportError {
    /// Invalid CSV structure or unavailable collection snapshot.
    #[error(transparent)]
    Preview(#[from] CsvPreviewError),
    /// At least one row cannot be imported under the requested policy.
    #[error("CSV import rejected; check the preview")]
    Rejected(CsvPreview),
    /// A transaction, ID allocation or insert failed.
    #[error("unable to complete CSV import")]
    Storage,
}

/// Apply confirmed raw CSV bytes for a trusted owner. Never updates a bottle
/// or release. Revalidates the file and checks stored IDs under the same
/// writer reservation as the inserts; a previous preview grants no rights.
/// CSV omits archive state, custom fields, history and distillery IDs. A new
/// release uses a fresh origin shared only by identical triples in this import.
/// On lost confirmation check the collection before attempting another import.
pub async fn import_csv(
    pool: &SqlitePool,
    input: &[u8],
    policy: CsvDuplicatePolicy,
) -> Result<CsvImport, CsvImportError> {
    csv_preview::parse(input)?
        .stage(pool, policy)
        .await?
        .commit()
        .await
}

// Keep counts private until commit. Dropping a staged import (for example,
// after the owner signs out while waiting for the writer) rolls it back.
pub(crate) struct PendingImport {
    tx: Transaction<'static, Sqlite>,
    counts: CsvImport,
}

impl PendingImport {
    pub(crate) async fn commit(self) -> Result<CsvImport, CsvImportError> {
        self.tx
            .commit()
            .await
            .map_err(|_| CsvImportError::Storage)?;
        Ok(self.counts)
    }
}

impl csv_preview::Parsed {
    // The desktop parses the upload off the async executor. Recheck the
    // collection under the writer reservation, just as for local callers.
    pub(crate) async fn stage(
        self,
        pool: &SqlitePool,
        policy: CsvDuplicatePolicy,
    ) -> Result<PendingImport, CsvImportError> {
        let tx = pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|_| CsvImportError::Storage)?;
        apply(tx, self, policy).await
    }
}

// The local file adapter must check the schema under the reservation used to write.
pub(crate) async fn import_current_csv(
    pool: &SqlitePool,
    input: &[u8],
    policy: CsvDuplicatePolicy,
) -> Result<CsvImport, CsvImportError> {
    let parsed = csv_preview::parse(input)?;
    let tx = begin_current_write(pool)
        .await
        .map_err(|_| CsvImportError::Storage)?;
    apply(tx, parsed, policy).await?.commit().await
}

async fn apply(
    mut tx: Transaction<'static, Sqlite>,
    mut parsed: csv_preview::Parsed,
    policy: CsvDuplicatePolicy,
) -> Result<PendingImport, CsvImportError> {
    use CsvImportError::Storage;
    let mut releases = parsed.check(&mut tx).await?;
    if parsed.issues.iter().flatten().any(|issue| {
        policy != CsvDuplicatePolicy::Skip || *issue != CsvPreviewIssueKind::ExistingBottle
    }) {
        return Err(CsvImportError::Rejected(parsed.report()));
    }

    let mut origins = HashMap::new();
    let mut result = CsvImport {
        inserted: 0,
        skipped: 0,
    };
    for (slot, mut row) in parsed.rows {
        if parsed.issues[slot].is_some() {
            result.skipped += 1;
            continue;
        }
        let release = row.bottle.release_id;
        if releases.insert(release.0) {
            if row.origin[0].is_some() {
                let id = match origins.entry(row.origin) {
                    Entry::Occupied(entry) => *entry.get(),
                    Entry::Vacant(entry) => {
                        let [name, country, region] = entry.key();
                        let mut id = [0; 16];
                        getrandom::fill(&mut id).map_err(|_| Storage)?;
                        id[6] = (id[6] & 0x0f) | 0x40;
                        id[8] = (id[8] & 0x3f) | 0x80;
                        catalog::insert_distillery(
                            &mut tx,
                            id,
                            name.as_deref().ok_or(Storage)?,
                            country.as_deref(),
                            region.as_deref(),
                        )
                        .await
                        .map_err(|_| Storage)?;
                        entry.insert(id);
                        id
                    }
                };
                row.release.distillery_id = Some(id);
            }
            if !catalog::save(&mut tx, release, &row.release, None)
                .await
                .map_err(|_| Storage)?
            {
                return Err(Storage);
            }
        }
        if !bottles::save(&mut tx, &row.bottle, None)
            .await
            .map_err(|_| Storage)?
        {
            return Err(Storage);
        }
        if row.metadata.tags().next().is_some() {
            metadata::append(&mut tx, &row.bottle, &row.metadata)
                .await
                .map_err(|_| Storage)?;
        }
        result.inserted += 1;
    }
    Ok(PendingImport { tx, counts: result })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{application::csv_columns::COLUMNS, storage};

    #[tokio::test]
    async fn cli_import_rejects_schema_drift_after_opening_the_writer() {
        let dir = tempfile::tempdir().unwrap();
        let live = storage::open(dir.path()).await.unwrap();
        let writer = storage::open_current_writer(dir.path()).await.unwrap();
        sqlx::query("CREATE INDEX unexpected_import_index ON bottle(location)")
            .execute(&live)
            .await
            .unwrap();
        let input = format!(
            "{}\n00000000-0000-0000-0000-000000000001,00000000-0000-0000-0000-000000000002,,Test,,,,,,,,750,750,sealed,,,,,[],\n",
            COLUMNS.join(",")
        );
        assert!(matches!(
            import_current_csv(&writer, input.as_bytes(), CsvDuplicatePolicy::Reject).await,
            Err(CsvImportError::Storage)
        ));
        let counts: (i64, i64) =
            sqlx::query_as("SELECT (SELECT count(*) FROM bottle), (SELECT count(*) FROM release)")
                .fetch_one(&live)
                .await
                .unwrap();
        assert_eq!(counts, (0, 0));

        sqlx::query("DROP INDEX unexpected_import_index")
            .execute(&live)
            .await
            .unwrap();
        let result = import_current_csv(&writer, input.as_bytes(), CsvDuplicatePolicy::Reject)
            .await
            .unwrap();
        assert_eq!(result.inserted, 1);
        assert_eq!(result.skipped, 0);
        writer.close().await;
        live.close().await;
    }
}
