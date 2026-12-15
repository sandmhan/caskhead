//! Output for the read-only collection statistics command.

use std::io::{self, Write};

use serde_json::{Value, json};

use crate::application::{
    analytics::{AnalyticsSnapshot, CatalogGroups, InventoryTotals, TastingTotals},
    uuid,
};

/// Write and flush one aggregate-only report without recent entries or individual notes.
pub(super) fn write_report(
    mut out: impl Write,
    snapshot: &AnalyticsSnapshot,
    json: bool,
) -> io::Result<()> {
    if json {
        serde_json::to_writer(&mut out, &project_json(snapshot))?;
        writeln!(out)?;
    } else {
        write_inventory(&mut out, &snapshot.inventory)?;
        write_catalog(&mut out, &snapshot.catalog)?;
        write_tastings(&mut out, &snapshot.tastings)?;
    }
    out.flush()
}

fn project_json(snapshot: &AnalyticsSnapshot) -> Value {
    let inventory = &snapshot.inventory;
    let catalog = &snapshot.catalog;
    let tastings = &snapshot.tastings;

    // Allowlist fields rather than serializing the snapshot. Exact totals use
    // decimal strings so consumers do not round them to floating-point values.
    let costs: Vec<_> = inventory
        .costs
        .iter()
        .map(|cost| {
            json!({
                "currency": cost.currency,
                "known_purchases": cost.known_purchases,
                "total_minor": cost.total_minor.to_string(),
            })
        })
        .collect();
    let categories: Vec<_> = catalog
        .categories
        .top
        .iter()
        .map(|row| {
            json!({
                "category": row.category,
                "bottle_count": row.bottle_count,
            })
        })
        .collect();
    let distilleries: Vec<_> = catalog
        .distilleries
        .top
        .iter()
        .map(|row| {
            json!({
                "id": uuid(row.id),
                "name": row.name,
                "bottle_count": row.bottle_count,
            })
        })
        .collect();
    let flavors: Vec<_> = tastings
        .top_flavors
        .iter()
        .map(|row| {
            json!({
                "tag": row.tag,
                "note_count": row.note_count,
            })
        })
        .collect();
    json!({
        "inventory": {
            "sealed": inventory.sealed,
            "opened": inventory.opened,
            "finished": inventory.finished,
            "unknown_cost": inventory.unknown_cost,
            "costs": costs,
            "known_abv": inventory.known_abv,
            "unknown_abv": inventory.unknown_abv,
            "total_proof_hundredths": inventory.total_proof_hundredths.to_string(),
        },
        "catalog": {
            "categories": {
                "top": categories,
                "remaining_bottles": catalog.categories.remaining_bottles,
                "unknown_bottles": catalog.categories.unknown_bottles,
            },
            "distilleries": {
                "top": distilleries,
                "remaining_bottles": catalog.distilleries.remaining_bottles,
                "unknown_bottles": catalog.distilleries.unknown_bottles,
            },
        },
        "tastings": {
            "note_count": tastings.note_count,
            "unrated_count": tastings.unrated_count,
            "rating_histogram": tastings.rating_histogram.as_slice(),
            "untagged_count": tastings.untagged_count,
            "top_flavors": flavors,
            "remaining_flavor_occurrences": tastings.remaining_flavor_occurrences,
        },
    })
}

fn write_inventory(out: &mut impl Write, inventory: &InventoryTotals) -> io::Result<()> {
    let InventoryTotals {
        sealed,
        opened,
        finished,
        unknown_cost,
        costs,
        known_abv,
        unknown_abv,
        total_proof_hundredths,
    } = inventory;
    let total = u128::from(*sealed) + u128::from(*opened) + u128::from(*finished);
    writeln!(
        out,
        "Bottles: {total} ({sealed} sealed, {opened} opened, {finished} finished)"
    )?;
    writeln!(out, "Acquisition cost by currency:")?;
    if costs.is_empty() {
        writeln!(out, "  No known acquisition costs")?;
    }
    for cost in costs {
        writeln!(
            out,
            "  {}: {} minor units (known purchases: {})",
            cost.currency.escape_debug(),
            cost.total_minor,
            cost.known_purchases,
        )?;
    }
    writeln!(out, "  Bottles with unknown cost: {unknown_cost}")?;

    let proof = if *known_abv == 0 {
        "unavailable".into()
    } else {
        let count = u128::from(*known_abv);
        // Round half up without adding to the sum or converting it to a float.
        let rounded = total_proof_hundredths / count
            + u128::from(2 * (total_proof_hundredths % count) >= count);
        format!("{}.{:02} mean", rounded / 100, rounded % 100)
    };
    writeln!(
        out,
        "US proof: {proof} ({known_abv} known, {unknown_abv} unknown)"
    )
}

fn write_catalog(out: &mut impl Write, catalog: &CatalogGroups) -> io::Result<()> {
    let categories = &catalog.categories;
    let distilleries = &catalog.distilleries;
    // Debug-quote stored labels so control characters cannot affect the terminal.
    writeln!(out, "\nCategories (top; bottle counts):")?;
    for row in &categories.top {
        writeln!(out, "  {:?}: {}", row.category, row.bottle_count)?;
    }
    writeln!(
        out,
        "  Other categories: {}; unknown category: {}",
        categories.remaining_bottles, categories.unknown_bottles,
    )?;
    writeln!(out, "Distilleries (top; bottle counts):")?;
    for row in &distilleries.top {
        writeln!(
            out,
            "  {:?} ({}): {}",
            row.name,
            uuid(row.id),
            row.bottle_count
        )?;
    }
    writeln!(
        out,
        "  Other distilleries: {}; unknown distillery: {}",
        distilleries.remaining_bottles, distilleries.unknown_bottles,
    )
}

fn write_tastings(out: &mut impl Write, tastings: &TastingTotals) -> io::Result<()> {
    writeln!(
        out,
        "\nTasting notes: {} ({} unrated, {} untagged)",
        tastings.note_count, tastings.unrated_count, tastings.untagged_count,
    )?;
    writeln!(out, "Flavors (top; note counts):")?;
    if tastings.top_flavors.is_empty() {
        writeln!(out, "  No flavor tags")?;
    }
    for row in &tastings.top_flavors {
        writeln!(out, "  {:?}: {}", row.tag, row.note_count)?;
    }
    writeln!(
        out,
        "  Other flavor tag occurrences: {}",
        tastings.remaining_flavor_occurrences
    )?;

    writeln!(out, "Ratings (out of 10; note counts):")?;
    if !tastings.rating_histogram.iter().any(|&count| count > 0) {
        return writeln!(out, "  No rated tasting notes");
    }
    for (tenths, count) in tastings.rating_histogram.iter().enumerate() {
        if *count > 0 {
            writeln!(out, "  {}.{}: {count}", tenths / 10, tenths % 10)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::write_report;
    use crate::{
        application::analytics::{
            AnalyticsSnapshot, Breakdown, CatalogGroups, Category, CurrencyTotal, Distillery,
            FlavorCount, InventoryTotals, RecentEntry, TastingTotals,
        },
        domain::BottleId,
    };
    use serde_json::{Value, json};
    use std::io::{self, Write};

    const CATEGORY: &str = "Rye\nsecond line";
    const DISTILLERY: &str = "Café\x1b[2J";
    const FLAVOR: &str = "smoke\r\t\"oak\"";
    const PRIVATE_LABEL: &str = "Private recent release";
    const DISTILLERY_UUID: &str = "00112233-4455-6677-8899-aabbccddeeff";

    fn empty_snapshot() -> AnalyticsSnapshot {
        AnalyticsSnapshot {
            inventory: InventoryTotals::default(),
            recent: vec![],
            catalog: CatalogGroups {
                categories: Breakdown {
                    top: vec![],
                    remaining_bottles: 0,
                    unknown_bottles: 0,
                },
                distilleries: Breakdown {
                    top: vec![],
                    remaining_bottles: 0,
                    unknown_bottles: 0,
                },
            },
            tastings: TastingTotals {
                note_count: 0,
                unrated_count: 0,
                rating_histogram: [0; 101],
                untagged_count: 0,
                top_flavors: vec![],
                remaining_flavor_occurrences: 0,
            },
        }
    }

    fn populated_snapshot() -> AnalyticsSnapshot {
        let mut snapshot = empty_snapshot();
        snapshot.inventory = InventoryTotals {
            sealed: 2,
            opened: 3,
            finished: 2,
            unknown_cost: 3,
            costs: vec![
                CurrencyTotal {
                    currency: "CAD".into(),
                    known_purchases: 1,
                    total_minor: 0,
                },
                CurrencyTotal {
                    currency: "USD".into(),
                    known_purchases: 3,
                    total_minor: 18_446_744_073_709_551_617,
                },
            ],
            known_abv: 4,
            unknown_abv: 3,
            total_proof_hundredths: 33_334,
        };
        snapshot.recent.push(RecentEntry {
            bottle_id: BottleId([0xff; 16]),
            name: PRIVATE_LABEL.into(),
        });
        snapshot.catalog.categories = Breakdown {
            top: vec![Category {
                category: CATEGORY.into(),
                bottle_count: 3,
            }],
            remaining_bottles: 2,
            unknown_bottles: 2,
        };
        snapshot.catalog.distilleries = Breakdown {
            top: vec![Distillery {
                id: 0x00112233445566778899aabbccddeeff_u128.to_be_bytes(),
                name: DISTILLERY.into(),
                bottle_count: 4,
            }],
            remaining_bottles: 1,
            unknown_bottles: 2,
        };
        snapshot.tastings.note_count = 4;
        snapshot.tastings.unrated_count = 1;
        snapshot.tastings.rating_histogram[0] = 1;
        snapshot.tastings.rating_histogram[17] = 1;
        snapshot.tastings.rating_histogram[100] = 1;
        snapshot.tastings.untagged_count = 2;
        snapshot.tastings.top_flavors.push(FlavorCount {
            tag: FLAVOR.into(),
            note_count: 2,
        });
        snapshot.tastings.remaining_flavor_occurrences = 1;
        snapshot
    }

    fn render(snapshot: &AnalyticsSnapshot, json: bool) -> String {
        let mut out = Vec::new();
        write_report(&mut out, snapshot, json).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn json_projects_only_aggregates_and_preserves_exact_totals() {
        let mut snapshot = populated_snapshot();
        snapshot.inventory.total_proof_hundredths = 18_446_744_073_709_551_619;
        let output = render(&snapshot, true);
        assert_eq!(output.bytes().filter(|&byte| byte == b'\n').count(), 1);
        assert!(output.ends_with('\n'));
        let parsed: Value = serde_json::from_str(&output).unwrap();
        let mut histogram = vec![0; 101];
        histogram[0] = 1;
        histogram[17] = 1;
        histogram[100] = 1;
        assert_eq!(
            parsed,
            json!({
                "inventory": {
                    "sealed": 2, "opened": 3, "finished": 2, "unknown_cost": 3,
                    "costs": [
                        {"currency": "CAD", "known_purchases": 1, "total_minor": "0"},
                        {"currency": "USD", "known_purchases": 3, "total_minor": "18446744073709551617"}
                    ],
                    "known_abv": 4, "unknown_abv": 3,
                    "total_proof_hundredths": "18446744073709551619"
                },
                "catalog": {
                    "categories": {
                        "top": [{"category": CATEGORY, "bottle_count": 3}],
                        "remaining_bottles": 2, "unknown_bottles": 2
                    },
                    "distilleries": {
                        "top": [{"id": DISTILLERY_UUID, "name": DISTILLERY, "bottle_count": 4}],
                        "remaining_bottles": 1, "unknown_bottles": 2
                    }
                },
                "tastings": {
                    "note_count": 4, "unrated_count": 1, "rating_histogram": histogram,
                    "untagged_count": 2, "top_flavors": [{"tag": FLAVOR, "note_count": 2}],
                    "remaining_flavor_occurrences": 1
                }
            })
        );
    }

    #[test]
    fn text_summarizes_counts_and_escapes_every_user_label() {
        let output = render(&populated_snapshot(), false);
        for line in [
            "Bottles: 7 (2 sealed, 3 opened, 2 finished)",
            "  CAD: 0 minor units (known purchases: 1)",
            "  USD: 18446744073709551617 minor units (known purchases: 3)",
            "  Bottles with unknown cost: 3",
            "US proof: 83.34 mean (4 known, 3 unknown)",
            "Categories (top; bottle counts):",
            r#"  "Rye\nsecond line": 3"#,
            "  Other categories: 2; unknown category: 2",
            "Distilleries (top; bottle counts):",
            r#"  "Café\u{1b}[2J" (00112233-4455-6677-8899-aabbccddeeff): 4"#,
            "  Other distilleries: 1; unknown distillery: 2",
            "Tasting notes: 4 (1 unrated, 2 untagged)",
            "Flavors (top; note counts):",
            r#"  "smoke\r\t\"oak\"": 2"#,
            "  Other flavor tag occurrences: 1",
            "Ratings (out of 10; note counts):",
            "  0.0: 1",
            "  1.7: 1",
            "  10.0: 1",
        ] {
            assert!(
                output.lines().any(|actual| actual == line),
                "missing {line:?}: {output}"
            );
        }
        assert!(output.ends_with('\n'));
        assert!(!output.contains(PRIVATE_LABEL));
        assert!(!output.contains("ffffffff-ffff-ffff-ffff-ffffffffffff"));
        assert!(!output.contains(['\x1b', '\r', '\t']));
    }

    #[test]
    fn text_distinguishes_missing_proof_and_ratings_from_known_zero() {
        let mut snapshot = empty_snapshot();
        let output = render(&snapshot, false);
        assert!(output.contains("Bottles: 0 (0 sealed, 0 opened, 0 finished)"));
        assert!(output.contains("No known acquisition costs"));
        assert!(output.contains("US proof: unavailable (0 known, 0 unknown)"));
        assert!(output.contains("No rated tasting notes"));
        assert!(output.contains("No flavor tags"));

        snapshot.inventory.sealed = 1;
        snapshot.inventory.unknown_cost = 1;
        snapshot.inventory.known_abv = 1;
        snapshot.tastings.note_count = 1;
        snapshot.tastings.untagged_count = 1;
        snapshot.tastings.rating_histogram[0] = 1;
        let output = render(&snapshot, false);
        assert!(output.contains("US proof: 0.00 mean (1 known, 0 unknown)"));
        assert!(output.lines().any(|line| line == "  0.0: 1"));
    }

    #[test]
    fn propagates_flush_failure_after_the_final_newline_in_both_formats() {
        #[derive(Default)]
        struct FlushFails {
            bytes: Vec<u8>,
            flush_calls: usize,
        }

        impl Write for FlushFails {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.bytes.write(bytes)
            }

            fn flush(&mut self) -> io::Result<()> {
                assert!(self.bytes.ends_with(b"\n"));
                self.flush_calls += 1;
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }

        for json in [false, true] {
            let mut out = FlushFails::default();
            let error = write_report(&mut out, &empty_snapshot(), json).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
            assert_eq!(out.flush_calls, 1);
        }
    }

    #[test]
    fn propagates_write_failure_in_both_formats() {
        for json in [false, true] {
            let out = &mut [][..];
            let error = write_report(out, &empty_snapshot(), json).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::WriteZero);
        }
    }
}
