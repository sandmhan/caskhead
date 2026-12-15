//! Local read-only wishlist listing.

use std::{
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use serde::Serialize;

use crate::{
    application::{self, InventoryError},
    domain::{WishId, WishPriority, WishTarget},
    storage::{self, wishlist::WishRow},
};

// Serialize only the listing projection, never the private draft or conversion record.
#[derive(Serialize)]
struct Item {
    wish_id: String,
    name: String,
    priority: &'static str,
    release_id: Option<String>,
    release_archived: Option<bool>,
    converted: bool,
}

#[derive(Serialize)]
struct Report {
    items: Vec<Item>,
    next_before: Option<String>,
}

impl Report {
    fn from_rows(wishes: Vec<WishRow>, more: bool) -> Option<Self> {
        let mut items = Vec::with_capacity(wishes.len());
        for row in wishes {
            let (name, release_id, release_archived) = match (row.draft.target, row.release) {
                (WishTarget::DraftName(name), None) => (name, None, None),
                (WishTarget::Release(id), Some((name, _, _, archived))) => {
                    (name, Some(application::uuid(id.0)), Some(archived))
                }
                _ => return None,
            };
            let priority = match row.draft.priority {
                WishPriority::Low => "low",
                WishPriority::Normal => "normal",
                WishPriority::High => "high",
            };
            items.push(Item {
                wish_id: application::uuid(row.id.0),
                name,
                priority,
                release_id,
                release_archived,
                converted: row.bottle.is_some(),
            });
        }
        let next_before = if more {
            Some(items.last()?.wish_id.clone())
        } else {
            None
        };
        Some(Self { items, next_before })
    }

    fn write(&self, mut out: impl Write, json: bool) -> io::Result<()> {
        if json {
            serde_json::to_writer(&mut out, self)?;
            writeln!(out)?;
        } else {
            let count = self.items.len();
            let noun = if count == 1 { "wish" } else { "wishes" };
            writeln!(out, "Wishlist: {count} {noun}")?;
            for item in &self.items {
                let release = match item.release_archived {
                    Some(true) => "retired release",
                    Some(false) => "active release",
                    None => "draft name",
                };
                let conversion = if item.converted {
                    "converted"
                } else {
                    "not converted"
                };
                // Quote names and escape control characters before terminal output.
                writeln!(
                    out,
                    "{}  {:?}  {}  [{release}; {conversion}]",
                    item.wish_id, item.name, item.priority,
                )?;
            }
            if let Some(cursor) = &self.next_before {
                writeln!(out, "Next page: add --before {cursor}")?;
            }
        }
        out.flush()
    }
}

/// Print up to ten saved wishes, newest first, from an existing current database.
/// `before` is an exclusive wish UUID; this command never initializes or upgrades storage.
pub async fn list_wishes(dir: &Path, before: Option<String>, json: bool) -> ExitCode {
    let before = if let Some(raw) = before {
        let Some(id) = super::parse_uuid(&raw) else {
            return error(ExitCode::from(2), "invalid wishlist cursor");
        };
        Some(WishId(id))
    } else {
        None
    };
    let pool = match storage::open_current_read_only(dir).await {
        Ok(pool) => pool,
        Err(error) => {
            return super::report_collection_open_error(
                &error,
                "wishlist requires an existing, valid current database",
            );
        }
    };
    let result = application::wish_page(&pool, before).await;
    pool.close().await;
    let report = match result {
        Ok(page) => Report::from_rows(page.wishes, page.more),
        Err(InventoryError::Missing) if before.is_some() => {
            return error(ExitCode::from(2), "wishlist cursor not found");
        }
        Err(_) => None,
    };
    let Some(report) = report else {
        return error(ExitCode::FAILURE, "could not read the wishlist");
    };
    if report.write(io::stdout().lock(), json).is_err() {
        return error(ExitCode::FAILURE, "could not write wishlist results");
    }
    ExitCode::SUCCESS
}

fn error(code: ExitCode, message: &str) -> ExitCode {
    let _ = writeln!(io::stderr().lock(), "caskhead: {message}");
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        BottleId, Price, ReleaseId, WishId, WishPriority, WishTarget, WishlistDraft,
    };
    use serde_json::{Value, json};

    const DRAFT_NAME: &str = "Draft \"rye\"\n\u{1b}[31m\t\u{202e}";
    const DRAFT_ID: &str = "abababab-abab-abab-abab-abababababab";
    const RETIRED_ID: &str = "cdcdcdcd-cdcd-cdcd-cdcd-cdcdcdcdcdcd";
    const ACTIVE_ID: &str = "efefefef-efef-efef-efef-efefefefefef";

    fn draft(target: WishTarget, priority: WishPriority) -> WishlistDraft {
        WishlistDraft {
            target,
            priority,
            target_price: Some(Price {
                minor: 12345,
                currency: "USD".into(),
            }),
            rarity: Some("private rarity".into()),
            date: Some("2024-02-29".into()),
            notes: Some("private notes".into()),
            links: vec!["https://example.test/private".into()],
        }
    }

    fn report(more: bool) -> Report {
        Report::from_rows(
            vec![
                WishRow {
                    id: WishId([0xab; 16]),
                    draft: draft(WishTarget::DraftName(DRAFT_NAME.into()), WishPriority::Low),
                    release: None,
                    bottle: None,
                },
                WishRow {
                    id: WishId([0xcd; 16]),
                    draft: draft(
                        WishTarget::Release(ReleaseId([0x12; 16])),
                        WishPriority::High,
                    ),
                    release: Some(("Current rye".into(), Some("private brand".into()), 2, true)),
                    bottle: Some(BottleId([0x34; 16])),
                },
                WishRow {
                    id: WishId([0xef; 16]),
                    draft: draft(
                        WishTarget::Release(ReleaseId([0x56; 16])),
                        WishPriority::Normal,
                    ),
                    release: Some(("Current malt".into(), None, 1, false)),
                    bottle: None,
                },
            ],
            more,
        )
        .unwrap()
    }

    #[test]
    fn json_projects_only_listing_fields_and_uses_the_last_wish_as_cursor() {
        let mut output = Vec::new();
        report(true).write(&mut output, true).unwrap();
        assert!(output.ends_with(b"\n"));
        assert_eq!(output.iter().filter(|&&byte| byte == b'\n').count(), 1);
        assert_eq!(
            serde_json::from_slice::<Value>(&output).unwrap(),
            json!({
                "items": [
                    {"wish_id": DRAFT_ID, "name": DRAFT_NAME, "priority": "low",
                     "release_id": null, "release_archived": null, "converted": false},
                    {"wish_id": RETIRED_ID, "name": "Current rye", "priority": "high",
                     "release_id": "12121212-1212-1212-1212-121212121212",
                     "release_archived": true, "converted": true},
                    {"wish_id": ACTIVE_ID, "name": "Current malt", "priority": "normal",
                     "release_id": "56565656-5656-5656-5656-565656565656",
                     "release_archived": false, "converted": false},
                ],
                "next_before": ACTIVE_ID,
            })
        );
    }

    #[test]
    fn text_escapes_names_and_shows_states_and_continuation() {
        let mut output = Vec::new();
        report(true).write(&mut output, false).unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            format!(
                "Wishlist: 3 wishes\n{DRAFT_ID}  {}  low  [draft name; not converted]\n\
                 {RETIRED_ID}  \"Current rye\"  high  [retired release; converted]\n\
                 {ACTIVE_ID}  \"Current malt\"  normal  [active release; not converted]\n\
                 Next page: add --before {ACTIVE_ID}\n",
                r#""Draft \"rye\"\n\u{1b}[31m\t\u{202e}""#,
            )
        );
    }

    #[test]
    fn single_wish_page_uses_a_singular_heading() {
        let mut page = report(false);
        page.items.truncate(1);
        let mut output = Vec::new();
        page.write(&mut output, false).unwrap();
        assert!(output.starts_with(b"Wishlist: 1 wish\n"));
    }

    #[test]
    fn final_and_empty_pages_do_not_advertise_a_continuation() {
        let mut output = Vec::new();
        report(false).write(&mut output, true).unwrap();
        let value = serde_json::from_slice::<Value>(&output).unwrap();
        assert_eq!(value.get("next_before"), Some(&Value::Null));
        output.clear();
        report(false).write(&mut output, false).unwrap();
        assert!(!String::from_utf8_lossy(&output).contains("--before"));
        output.clear();
        let empty = Report::from_rows(Vec::new(), false).unwrap();
        empty.write(&mut output, true).unwrap();
        assert_eq!(output, b"{\"items\":[],\"next_before\":null}\n");
        output.clear();
        empty.write(&mut output, false).unwrap();
        assert_eq!(output, b"Wishlist: 0 wishes\n");
    }

    struct FlushFailure(Vec<u8>);

    impl Write for FlushFailure {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "flush failed"))
        }
    }

    #[test]
    fn both_formats_propagate_flush_failure_after_the_final_newline() {
        let report = report(true);
        for json in [false, true] {
            let mut out = FlushFailure(Vec::new());
            assert_eq!(
                report.write(&mut out, json).unwrap_err().kind(),
                io::ErrorKind::BrokenPipe
            );
            assert!(out.0.ends_with(b"\n"));
        }
    }
}
