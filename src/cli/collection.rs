use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use serde::Serialize;

use super::{Add, Browse, add::Target};
use crate::{
    application::{self, InventoryError},
    domain::{BottleId, BottleStatus, ReleaseId},
    storage,
};

// Explicit projection: never serialize the bottle's acquisition details.
#[derive(Serialize)]
struct Item {
    bottle_id: String,
    release_id: String,
    release_revision: String,
    release_archived: bool,
    name: String,
    brand: Option<String>,
    kind: Option<String>,
    status: &'static str,
    capacity_ml: u32,
    remaining_ml: u32,
    archived: bool,
}

#[derive(Serialize)]
struct Report {
    page: u32,
    page_size: u16,
    has_more: bool,
    items: Vec<Item>,
}

impl Report {
    fn write(&self, mut out: impl Write, json: bool) -> io::Result<()> {
        if json {
            serde_json::to_writer(&mut out, self)?;
            writeln!(out)?;
        } else {
            writeln!(out, "Page {}: {} bottles", self.page, self.items.len())?;
            for item in &self.items {
                // Escape control characters in imported names before terminal output.
                writeln!(
                    out,
                    "{}  {:?}  {}  {}/{} mL{}",
                    item.bottle_id,
                    item.name,
                    item.status,
                    item.remaining_ml,
                    item.capacity_ml,
                    if item.archived { "  [archived]" } else { "" }
                )?;
            }
            if self.has_more {
                writeln!(out, "More results available.")?;
            }
        }
        out.flush()
    }
}

/// Print one page from an existing current collection. Never initialize or migrate it.
pub async fn browse_collection(dir: &Path, command: Browse) -> ExitCode {
    let (query, json) = command.into_query();
    let pool = match open_collection_reader(dir).await {
        Ok(pool) => pool,
        Err(code) => return code,
    };
    let result = application::collection(&pool, &query).await;
    pool.close().await;
    let Ok(page) = result else {
        eprintln!("caskhead: could not read the collection");
        return ExitCode::FAILURE;
    };
    let items = page
        .items
        .into_iter()
        .map(|item| {
            let bottle = item.bottle;
            Item {
                bottle_id: application::uuid(bottle.id.0),
                release_id: application::uuid(bottle.release_id.0),
                release_revision: item.release_revision.to_string(),
                release_archived: item.release_archived,
                name: item.name,
                brand: item.brand,
                kind: item.kind,
                status: match bottle.contents.status() {
                    BottleStatus::Sealed => "sealed",
                    BottleStatus::Opened => "opened",
                    BottleStatus::Finished => "finished",
                },
                capacity_ml: bottle.contents.capacity_ml(),
                remaining_ml: bottle.contents.remaining_ml(),
                archived: bottle.archived,
            }
        })
        .collect();
    let report = Report {
        page: query.page,
        page_size: query.page_size,
        has_more: page.has_more,
        items,
    };
    if report.write(io::stdout().lock(), json).is_err() {
        eprintln!("caskhead: could not write collection results");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn open_collection_reader(dir: &Path) -> Result<sqlx::SqlitePool, ExitCode> {
    storage::open_current_read_only(dir).await.map_err(|error| {
        super::report_collection_open_error(
            &error,
            "collection requires an existing, valid current database",
        )
    })
}

/// Print private aggregates from one read-only snapshot, without recent purchases.
pub async fn collection_stats(dir: &Path, json: bool) -> ExitCode {
    let pool = match open_collection_reader(dir).await {
        Ok(pool) => pool,
        Err(code) => return code,
    };
    let result = application::analytics::analytics_snapshot(&pool).await;
    pool.close().await;
    let Ok(snapshot) = result else {
        eprintln!("caskhead: could not read collection statistics");
        return ExitCode::FAILURE;
    };
    if super::stats::write_report(io::stdout().lock(), &snapshot, json).is_err() {
        eprintln!("caskhead: could not write collection statistics");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn new_id() -> Result<[u8; 16], getrandom::Error> {
    let mut id = [0; 16];
    getrandom::fill(&mut id)?;
    id[6] = (id[6] & 0x0f) | 0x40;
    id[8] = (id[8] & 0x3f) | 0x80;
    Ok(id)
}

#[derive(Serialize)]
struct Added {
    bottle_id: String,
    release_id: String,
}

impl Added {
    fn write(&self, mut out: impl Write, json: bool) -> io::Result<()> {
        if json {
            serde_json::to_writer(&mut out, self)?;
            writeln!(out)?;
        } else {
            writeln!(
                out,
                "Added bottle {} to release {}.",
                self.bottle_id, self.release_id
            )?;
        }
        out.flush()
    }
}

/// Commit one confirmed purchase. Report IDs only after the transaction commits.
pub async fn add_bottle(dir: &Path, add: Add) -> ExitCode {
    let (target, contents, acquisition, json) = match add.into_draft() {
        Ok(draft) => draft,
        Err(message) => {
            eprintln!("caskhead: {message}");
            return ExitCode::from(2);
        }
    };
    let (Ok(bottle), Ok(release)) = (new_id(), new_id()) else {
        eprintln!("caskhead: could not allocate identifiers");
        return ExitCode::FAILURE;
    };
    let pool = match storage::open_current_writer(dir).await {
        Ok(pool) => pool,
        Err(error) => {
            return super::report_collection_open_error(
                &error,
                "add requires an existing, valid current database",
            );
        }
    };
    // The schema could have changed since the read-only preflight.
    let Ok(tx) = storage::begin_current_write(&pool).await else {
        pool.close().await;
        eprintln!("caskhead: could not verify the collection for writing");
        return ExitCode::FAILURE;
    };
    let id = BottleId(bottle);
    let result = match target {
        Target::New(details) => {
            application::create_release_with_bottle_in(
                tx,
                ReleaseId(release),
                &details,
                id,
                contents,
                acquisition,
            )
            .await
        }
        Target::Existing(release_id, revision) => {
            application::create_bottle_at_revision_in(
                tx,
                id,
                release_id,
                revision,
                contents,
                acquisition,
            )
            .await
        }
    };
    pool.close().await;
    let added = match result {
        Ok(saved) => Added {
            bottle_id: application::uuid(saved.id.0),
            release_id: application::uuid(saved.release_id.0),
        },
        Err(InventoryError::Storage(_) | InventoryError::PhotoStorage) => {
            eprintln!("caskhead: add failed; check the collection before retrying");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("caskhead: {error}");
            return ExitCode::from(2);
        }
    };
    if added.write(io::stdout().lock(), json).is_err() {
        eprintln!(
            "caskhead: bottle committed but report failed; check the collection before retrying"
        );
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
