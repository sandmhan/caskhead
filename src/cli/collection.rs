use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use serde::Serialize;

use super::Browse;
use crate::{application, domain::BottleStatus, storage};

// Explicit projection: never serialize the bottle's acquisition details.
#[derive(Serialize)]
struct Item {
    bottle_id: String,
    release_id: String,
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
    let Ok(pool) = storage::open_current_read_only(dir).await else {
        eprintln!("caskhead: collection requires an existing, valid current database");
        return ExitCode::FAILURE;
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
