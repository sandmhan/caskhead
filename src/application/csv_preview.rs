use std::collections::{HashMap, HashSet};

use super::{csv_columns::COLUMNS, csv_records, csv_row};
use crate::storage::csv_preview::current;
use sqlx::{SqliteConnection, SqlitePool};

/// A read-only report, not a plan, reservation, or authorization to write.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct CsvPreview {
    /// Number of data records, including rejected records; excludes the header.
    pub data_records: usize,
    /// One issue per rejected record, in input order. No submitted values.
    pub issues: Vec<CsvPreviewIssue>,
}

/// A problem with one data record in an otherwise structurally valid CSV.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct CsvPreviewIssue {
    /// One-based logical record number: the header is 1, even with multiline cells.
    pub record: usize,
    /// The first applicable rejection reason.
    #[serde(flatten)]
    pub kind: CsvPreviewIssueKind,
}

/// Fixed preview diagnostics. A later import must explicitly handle duplicates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", content = "field", rename_all = "snake_case")]
pub enum CsvPreviewIssueKind {
    /// The named column failed validation.
    InvalidField(&'static str),
    /// More than one valid record in this file uses the same bottle ID.
    RepeatedBottleId,
    /// Valid records sharing a release ID disagree about its CSV fields.
    ConflictingReleaseRows,
    /// The bottle ID already exists, including archived bottles.
    ExistingBottle,
    /// The referenced stored release is retired.
    RetiredRelease,
    /// The stored release and the CSV disagree about represented fields.
    ChangedRelease,
}

/// Fatal preview failures. Neither variant includes submitted or stored values.
#[derive(Debug, thiserror::Error)]
pub enum CsvPreviewError {
    /// Invalid size, header, syntax, or encoding; no partial report is returned.
    #[error("CSV record {record}: {reason}")]
    InvalidCsv {
        /// Logical record number (1 for a file-level error).
        record: usize,
        /// Fixed diagnostic, never input text.
        reason: &'static str,
    },
    /// The current collection snapshot could not be read.
    #[error("unable to read collection for CSV preview")]
    Storage,
}

/// Validate raw Caskhead CSV for a trusted owner and check IDs against one
/// collection snapshot. The header maps the exact 20 column names in any order.
/// Accepts at most 64 MiB, 128 KiB per encoded record, and 10,000 data records.
/// Spreadsheet-safe apostrophes are not reversed. This only queries the
/// collection; it writes no collection records, reads no input path, and
/// cannot commit an import.
///
/// Validate fields first, then report duplicate bottles or conflicting releases
/// across field-valid file rows. Only remaining rows are checked against stored
/// data (existing bottle, retired release, then differing release fields).
pub async fn preview_csv(pool: &SqlitePool, input: &[u8]) -> Result<CsvPreview, CsvPreviewError> {
    parse(input)?.preview(pool).await
}

pub(crate) struct Parsed {
    pub(super) rows: Vec<(usize, csv_row::Row)>,
    pub(super) issues: Vec<Option<CsvPreviewIssueKind>>,
}

pub(crate) fn parse(input: &[u8]) -> Result<Parsed, CsvPreviewError> {
    use CsvPreviewIssueKind::*;
    let cells = csv_records::records(input, &COLUMNS)
        .map_err(|(record, reason)| CsvPreviewError::InvalidCsv { record, reason })?;
    let data_records = cells.len();
    let mut issues = vec![None; data_records];
    let mut rows = Vec::new();
    for (slot, cells) in cells.into_iter().enumerate() {
        match csv_row::parse(&cells) {
            Ok(row) => rows.push((slot, row)),
            Err(field) => issues[slot] = Some(InvalidField(field)),
        }
    }

    let mut bottle_ids = HashSet::new();
    let mut duplicates = HashSet::new();
    let mut releases = HashMap::<_, &csv_row::Row>::new();
    let mut disagreements = HashSet::new();
    for (_, row) in &rows {
        if !bottle_ids.insert(row.bottle.id.0) {
            duplicates.insert(row.bottle.id.0);
        }
        let first = releases.entry(row.bottle.release_id.0).or_insert(row);
        if first.release != row.release || first.origin != row.origin {
            disagreements.insert(row.bottle.release_id.0);
        }
    }
    rows.retain(|(slot, row)| {
        let issue = if duplicates.contains(&row.bottle.id.0) {
            Some(RepeatedBottleId)
        } else if disagreements.contains(&row.bottle.release_id.0) {
            Some(ConflictingReleaseRows)
        } else {
            None
        };
        issues[*slot] = issue;
        issue.is_none()
    });

    Ok(Parsed { rows, issues })
}

impl Parsed {
    pub(crate) async fn preview(
        mut self,
        pool: &SqlitePool,
    ) -> Result<CsvPreview, CsvPreviewError> {
        if !self.rows.is_empty() {
            let mut tx = pool.begin().await.map_err(|_| CsvPreviewError::Storage)?;
            self.check(&mut tx).await?;
            tx.commit().await.map_err(|_| CsvPreviewError::Storage)?;
        }
        Ok(self.report())
    }

    // Caller holds a snapshot for preview, or the writer reservation for import.
    pub(super) async fn check(
        &mut self,
        db: &mut SqliteConnection,
    ) -> Result<HashSet<[u8; 16]>, CsvPreviewError> {
        use CsvPreviewIssueKind::*;
        let mut existing = HashSet::new();
        // Three parameters per row, below even the older 999-parameter limit.
        for batch in self.rows.chunks(300) {
            let ids = batch
                .iter()
                .map(|(_, row)| (row.bottle.id, row.bottle.release_id));
            let matches = current(db, ids)
                .await
                .map_err(|_| CsvPreviewError::Storage)?;
            if matches.len() != batch.len() {
                return Err(CsvPreviewError::Storage);
            }
            for ((slot, row), current) in batch.iter().zip(matches) {
                self.issues[*slot] = if current.bottle_exists {
                    Some(ExistingBottle)
                } else {
                    match current.release {
                        Some(release) if release.retired => Some(RetiredRelease),
                        Some(release)
                            if release.details != row.release || release.origin != row.origin =>
                        {
                            Some(ChangedRelease)
                        }
                        Some(_) => {
                            existing.insert(row.bottle.release_id.0);
                            None
                        }
                        None => None,
                    }
                };
            }
        }
        Ok(existing)
    }

    pub(super) fn report(&self) -> CsvPreview {
        let issues = self
            .issues
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(slot, kind)| {
                kind.map(|kind| CsvPreviewIssue {
                    record: slot + 2,
                    kind,
                })
            })
            .collect();
        CsvPreview {
            data_records: self.issues.len(),
            issues,
        }
    }
}
