mod document;

use crate::storage::{begin_current_write, json_projections::TABLES};
use JsonImportError::{Invalid, Storage};
use document::{Cell, Document, Record, Rows};
use sqlx::{QueryBuilder, Sqlite, SqliteConnection, SqlitePool};

type Result<T> = std::result::Result<T, JsonImportError>;

/// Fixed diagnostics only: neither document contents nor SQL errors are public.
#[derive(Debug, thiserror::Error)]
pub enum JsonImportError {
    /// Unsupported format, invalid record or inconsistent relationships.
    #[error("invalid or unsupported logical JSON collection")]
    Invalid,
    /// Logical import never merges with or replaces an existing collection.
    #[error("JSON import requires an empty collection")]
    NotEmpty,
    /// Could not verify the current schema, acquire the writer or commit.
    #[error("unable to import the JSON collection; check the destination")]
    Storage,
}

impl From<serde_json::Error> for JsonImportError {
    fn from(_: serde_json::Error) -> Self {
        Invalid
    }
}

impl From<sqlx::Error> for JsonImportError {
    fn from(error: sqlx::Error) -> Self {
        // SQLite's low byte is the primary result code. Include NOT NULL
        // and RAISE(ABORT) from our history/metadata triggers, which SQLx
        // does not classify as CHECK violations. Never expose SQL messages.
        const SQLITE_CONSTRAINT: i32 = 19;
        if error
            .as_database_error()
            .and_then(|e| e.code())
            .and_then(|code| code.parse::<i32>().ok())
            .is_some_and(|code| code & 0xff == SQLITE_CONSTRAINT)
        {
            Invalid
        } else {
            Storage
        }
    }
}

/// Import one private, version 1 logical export (at most 64 MiB) for an
/// authorized owner. Requires an empty, current collection. No photos are
/// restored. Validation and all writes share one writer reservation.
///
/// ```no_run
/// # async fn example(pool: &sqlx::SqlitePool, bytes: &[u8]) -> Result<(), caskhead::application::JsonImportError> {
/// caskhead::application::import_json(pool, bytes).await?;
/// # Ok(()) }
/// ```
pub async fn import_json(
    pool: &SqlitePool,
    bytes: &[u8],
) -> std::result::Result<(), JsonImportError> {
    let mut doc = Document::parse(bytes)?;
    let mut tx = begin_current_write(pool).await.map_err(|_| Storage)?;
    let fk: bool = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&mut *tx)
        .await?;
    let unchecked: bool = sqlx::query_scalar("PRAGMA ignore_check_constraints")
        .fetch_one(&mut *tx)
        .await?;
    if !fk || unchecked {
        return Err(Storage);
    }
    for table in TABLES.iter().map(|&(name, _)| name).chain(["photo"]) {
        let mut check = QueryBuilder::<Sqlite>::new("SELECT 1 FROM main.");
        check.push(table).push(" LIMIT 1");
        if check.build().fetch_optional(&mut *tx).await?.is_some() {
            return Err(JsonImportError::NotEmpty);
        }
    }
    for table in ["distillery", "release", "barcode"] {
        load(&mut tx, &mut doc, table).await?;
    }
    replay(&mut tx, &mut doc).await?;
    for table in [
        "bottle_tag",
        "bottle_field",
        "tasting",
        "tasting_tag",
        "wishlist",
        "wishlist_link",
        "wishlist_conversion",
        "flight",
        "flight_item",
        "infinity",
        "infinity_entry",
        "collectible_set",
        "slot",
    ] {
        load(&mut tx, &mut doc, table).await?;
    }
    doc.finish()?;
    if sqlx::query("PRAGMA main.foreign_key_check")
        .fetch_optional(&mut *tx)
        .await?
        .is_some()
    {
        return Err(Invalid);
    }
    validate(&mut tx).await?;
    tx.commit().await?;
    Ok(())
}

impl From<crate::storage::JsonCheckError> for JsonImportError {
    fn from(error: crate::storage::JsonCheckError) -> Self {
        match error {
            crate::storage::JsonCheckError::Invalid(_) => Invalid,
            crate::storage::JsonCheckError::Storage(_) => Storage,
        }
    }
}

async fn validate(db: &mut SqliteConnection) -> Result<()> {
    crate::storage::json_catalog_check::validate(db).await?;
    crate::storage::json_journal_check::validate(db).await?;
    crate::storage::json_tools_check::validate(db).await?;
    Ok(())
}

async fn load(
    db: &mut SqliteConnection,
    doc: &mut Document<'_>,
    table: &'static str,
) -> Result<()> {
    let mut rows = doc.rows(db, table).await?;
    while let Some(record) = rows.next()? {
        insert(db, &rows, record).await?;
    }
    Ok(())
}

async fn insert(db: &mut SqliteConnection, rows: &Rows<'_>, mut record: Record) -> Result<()> {
    // Table names come from the fixed import order, never from JSON. Bind in
    // verified schema order so SQLite affinity cannot silently change wire types.
    let mut query = QueryBuilder::<Sqlite>::new("INSERT INTO main.");
    query.push(rows.table).push(" VALUES (");
    let mut values = query.separated(",");
    for (name, _, _) in &rows.columns {
        match record.remove(name).ok_or(Invalid)? {
            Cell::Null => values.push_bind(None::<i64>),
            Cell::Id(id) => values.push_bind(id),
            Cell::Number(n) => values.push_bind(n),
            Cell::Text(s) => values.push_bind(s),
        };
    }
    query.push(")");
    if rows.table == "bottle" {
        query.push(
            " ON CONFLICT(id) DO UPDATE SET
            purchase_date=excluded.purchase_date, cost_minor=excluded.cost_minor,
            currency=excluded.currency, capacity_ml=excluded.capacity_ml,
            remaining_ml=excluded.remaining_ml, status=excluded.status,
            location=excluded.location, archive_at=excluded.archive_at,
            updated_at=excluded.updated_at, revision=excluded.revision",
        );
    }
    query.build().execute(db).await?;
    Ok(())
}

/// Merge three ordered streams without buffering a bottle's full history.
/// Each old state passes through the live row and its CHECKs. The normal
/// update trigger writes history; markers are inserted while still current.
async fn replay(db: &mut SqliteConnection, doc: &mut Document<'_>) -> Result<()> {
    let mut live = doc.rows(db, "bottle").await?;
    let mut history = doc.rows(db, "bottle_history").await?;
    let mut metadata = doc.rows(db, "bottle_metadata").await?;
    let mut prior = history.next()?;
    let mut marker = metadata.next()?;
    while let Some(current) = live.next()? {
        let id = current.get("id").ok_or(Invalid)?.clone();
        let release = current.get("release_id").ok_or(Invalid)?.clone();
        let created = current.get("created_at").ok_or(Invalid)?.clone();
        let mut revision = 1;
        let mut final_state = Some(current);
        while final_state.is_some() {
            let state = if prior.as_ref().and_then(|r| r.get("bottle_id")) == Some(&id) {
                let mut state = prior.take().ok_or(Invalid)?;
                state.remove("bottle_id");
                state.insert("id".into(), id.clone());
                state.insert("created_at".into(), created.clone());
                prior = history.next()?;
                state
            } else {
                final_state.take().ok_or(Invalid)?
            };
            // History belongs to the same purchase and never changes its release.
            if state.get("revision") != Some(&Cell::Number(revision))
                || state.get("release_id") != Some(&release)
            {
                return Err(Invalid);
            }
            insert(db, &live, state).await?;
            if marker.as_ref().is_some_and(|r| {
                r.get("bottle_id") == Some(&id)
                    && r.get("revision") == Some(&Cell::Number(revision))
            }) {
                insert(db, &metadata, marker.take().ok_or(Invalid)?).await?;
                marker = metadata.next()?;
            }
            revision += 1;
        }
    }
    if prior.is_some() || marker.is_some() {
        return Err(Invalid);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn validator_query_failures_are_storage_errors() {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        // Force a real query failure in each pass after checking the schema.
        for sql in [
            "DROP TABLE barcode",
            "DROP TABLE tasting_tag",
            "DROP TABLE slot",
        ] {
            let mut tx = begin_current_write(&pool).await.unwrap();
            sqlx::query(sql).execute(&mut *tx).await.unwrap();
            assert!(matches!(validate(&mut tx).await, Err(Storage)), "{sql}");
            tx.rollback().await.unwrap();
        }
        pool.close().await;
    }
}
