use super::csv_columns::COLUMNS;
use crate::{domain::CollectionQuery, storage::bottles};
use sqlx::{Row, SqlitePool, sqlite::SqliteRow};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio_stream::StreamExt;

/// Spreadsheet protection changes the exported text, never the stored record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CsvMode {
    /// Prefix potentially active cells with an apostrophe.
    #[default]
    SpreadsheetSafe,
    /// Preserve values for machine import. Warn the owner before opting in:
    /// opening this output in a spreadsheet may execute formulas.
    Raw,
}

/// Export errors. Keep source details and partial output private.
#[derive(Debug, thiserror::Error)]
pub enum CsvError {
    /// Invalid collection request; no bytes written.
    #[error("invalid {0}")]
    Invalid(&'static str),
    /// Reading the snapshot failed.
    #[error("unable to read collection")]
    Storage(#[from] sqlx::Error),
    /// A record could not be encoded.
    #[error("unable to encode CSV record")]
    Encoding(#[from] csv::Error),
    /// The destination could not accept the complete export.
    #[error("unable to write CSV")]
    Output(#[from] std::io::Error),
}

pub(crate) fn uuid(bytes: [u8; 16]) -> String {
    let hex = format!("{:032x}", u128::from_be_bytes(bytes));
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn fields(row: &SqliteRow, mode: CsvMode) -> sqlx::Result<[String; 20]> {
    let text = |column: &str| -> sqlx::Result<String> {
        let mut value = row
            .try_get::<Option<String>, _>(column)?
            .unwrap_or_default();
        if mode == CsvMode::SpreadsheetSafe
            && (value.starts_with(['\t', '\r', '\n'])
                || value.trim_start().starts_with(['=', '+', '-', '@']))
        {
            value.insert(0, '\'');
        }
        Ok(value)
    };
    let number = |column: &str| -> sqlx::Result<String> {
        Ok(row
            .try_get::<Option<i64>, _>(column)?
            .map(|v| v.to_string())
            .unwrap_or_default())
    };
    let abv = row
        .try_get::<Option<u16>, _>("abv_bp")?
        .map(|bp| format!("{}.{:02}", bp / 100, bp % 100))
        .unwrap_or_default();
    Ok([
        uuid(row.try_get("id")?),
        uuid(row.try_get("release_id")?),
        text("brand")?,
        text("name")?,
        text("type")?,
        text("distillery")?,
        text("country")?,
        text("region")?,
        number("age_years")?,
        abv,
        text("batch")?,
        number("capacity_ml")?,
        number("remaining_ml")?,
        text("status")?,
        text("purchase_date")?,
        number("cost_minor")?,
        text("currency")?,
        text("location")?,
        text("tags")?,
        text("notes")?,
    ])
}

// Encode one record at a time so a slow destination applies backpressure to SQLx.
fn record(values: [&str; 20]) -> Result<Vec<u8>, CsvError> {
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    writer.write_record(values)?;
    Ok(writer.into_inner().map_err(|e| e.into_error())?)
}

/// Stream an owner-only UTF-8 CSV of every current bottle matching the collection
/// filters, in list order. Page parameters are validated but never truncate export.
/// Includes private costs and release notes. Not a backup. Discard partial bytes on
/// failure or cancellation. Only use a trusted destination: a slow sink holds a read snapshot.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, file: &mut tokio::fs::File) -> Result<(), caskhead::application::CsvError> {
/// use caskhead::{application::{CsvMode, export_csv}, domain::CollectionQuery};
/// export_csv(pool, &CollectionQuery::default(), CsvMode::default(), file).await?;
/// # Ok(()) }
/// ```
pub async fn export_csv(
    pool: &SqlitePool,
    query: &CollectionQuery,
    mode: CsvMode,
    destination: &mut (impl AsyncWrite + Unpin),
) -> Result<(), CsvError> {
    export_csv_counted(pool, query, mode, destination)
        .await
        .map(|_| ())
}

/// Count complete data records from this snapshot, not physical lines or a second query.
pub(crate) async fn export_csv_counted(
    pool: &SqlitePool,
    query: &CollectionQuery,
    mode: CsvMode,
    destination: &mut (impl AsyncWrite + Unpin),
) -> Result<u64, CsvError> {
    query.validate().map_err(CsvError::Invalid)?;
    destination.write_all(&record(COLUMNS)?).await?;
    let mut records = 0;
    let mut statement = bottles::export_query(query);
    let mut rows = statement.build().fetch(pool);
    while let Some(row) = rows.try_next().await? {
        let values = fields(&row, mode)?;
        destination
            .write_all(&record(values.each_ref().map(String::as_str))?)
            .await?;
        records += 1;
    }
    destination.flush().await?;
    Ok(records)
}
