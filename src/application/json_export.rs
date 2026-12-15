use super::export::uuid;
use crate::storage::{current_snapshot, json_projections::TABLES};
use serde_json::{Map, Value};
use sqlx::{Column, Row, SqlitePool, TypeInfo, ValueRef, sqlite::SqliteRow};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio_stream::StreamExt;

/// Private logical exports never include record values or SQL in diagnostics.
#[derive(Debug, thiserror::Error)]
pub enum JsonExportError {
    /// The current schema, references or record could not be verified or read.
    #[error("unable to read the collection for JSON export")]
    Storage,
    /// The destination could not accept the complete document.
    #[error("unable to write JSON export")]
    Output,
}

impl From<sqlx::Error> for JsonExportError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}

impl From<std::io::Error> for JsonExportError {
    fn from(_: std::io::Error) -> Self {
        Self::Output
    }
}

fn record(table: &str, row: &SqliteRow) -> Result<Vec<u8>, JsonExportError> {
    let mut object = Map::new();
    for (i, column) in row.columns().iter().enumerate() {
        let name = column.name();
        let raw = row.try_get_raw(i)?;
        // Values that can exceed the exact integer range in browser JSON parsers
        // always use decimal strings, even when the particular value is small.
        let value = if raw.is_null() {
            Value::Null
        } else {
            match raw.type_info().name() {
                "BLOB" => Value::String(uuid(row.try_get(i)?)),
                "TEXT" => Value::String(row.try_get(i)?),
                "INTEGER" => {
                    let number: i64 = row.try_get(i)?;
                    if matches!(
                        name,
                        "revision" | "cost_minor" | "target_minor" | "integer_value"
                    ) || (table == "infinity_entry" && name == "position")
                    {
                        Value::String(number.to_string())
                    } else {
                        Value::from(number)
                    }
                }
                _ => return Err(JsonExportError::Storage),
            }
        };
        object.insert(name.to_owned(), value);
    }
    serde_json::to_vec(&object).map_err(|_| JsonExportError::Storage)
}

/// Stream one private logical snapshot for an authorized owner, including
/// archived records, prior revisions and unrevealed flight assignments. Not a
/// backup: no photos. A slow sink holds the read snapshot. Discard partial
/// bytes on error or cancellation; only publish the destination on success.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, file: &mut tokio::fs::File) -> Result<(), caskhead::application::JsonExportError> {
/// caskhead::application::export_json(pool, file).await?;
/// # Ok(()) }
/// ```
pub async fn export_json(
    pool: &SqlitePool,
    destination: &mut (impl AsyncWrite + Unpin),
) -> Result<(), JsonExportError> {
    let mut tx = current_snapshot(pool)
        .await
        .map_err(|_| JsonExportError::Storage)?;
    let timestamp: String = sqlx::query_scalar("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')")
        .fetch_one(&mut *tx)
        .await?;
    let header = format!(r#"{{"schema_version":1,"exported_at":"{timestamp}","entities":{{"#);
    destination.write_all(header.as_bytes()).await?;
    for (index, &(table, statement)) in TABLES.iter().enumerate() {
        if index != 0 {
            destination.write_all(b",").await?;
        }
        // Table names and queries are fixed by the format, never read from input.
        destination
            .write_all(format!(r#""{table}":["#).as_bytes())
            .await?;
        let mut rows = sqlx::query(statement).fetch(&mut *tx);
        let mut first = true;
        while let Some(row) = rows.try_next().await? {
            if !first {
                destination.write_all(b",").await?;
            }
            first = false;
            destination.write_all(&record(table, &row)?).await?;
        }
        destination.write_all(b"]").await?;
    }
    tx.commit().await?;
    destination.write_all(b"}}\n").await?;
    destination.flush().await?;
    Ok(())
}
