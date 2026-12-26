//! Inventory totals for the private desktop dashboard.
use super::collection::text;
use crate::application::analytics::{AnalyticsSnapshot, InventoryTotals};

/// Render the inventory section of the authenticated owner's dashboard.
pub(super) fn render(report: &AnalyticsSnapshot) -> String {
    render_totals(&report.inventory)
}

fn render_totals(inventory: &InventoryTotals) -> String {
    format!(
        "<section>\n<h2>Inventory</h2>\n{}{}</section>",
        counts(inventory),
        breakdown(inventory)
    )
}

pub(super) fn counts(inventory: &InventoryTotals) -> String {
    let InventoryTotals {
        sealed,
        opened,
        finished,
        ..
    } = inventory;
    let total = u128::from(*sealed) + u128::from(*opened) + u128::from(*finished);
    let empty = if total == 0 {
        "<p>No bottles in this inventory.</p>\n"
    } else {
        ""
    };
    format!(
        r#"{empty}<dl class="inventory-totals" aria-label="Bottles by status">
<div><dt>Total bottles</dt><dd>{total}</dd></div>
<div><dt>Sealed</dt><dd>{sealed}</dd></div>
<div><dt>Opened</dt><dd>{opened}</dd></div>
<div><dt>Finished</dt><dd>{finished}</dd></div>
</dl>
"#
    )
}

pub(super) fn breakdown(inventory: &InventoryTotals) -> String {
    let InventoryTotals {
        unknown_cost,
        known_abv,
        unknown_abv,
        costs,
        ..
    } = inventory;
    let mut html = format!(
        r#"<div class="inventory-breakdown"><div>
<p>Purchases with unknown cost: {unknown_cost}.</p>
"#
    );
    if costs.is_empty() {
        html.push_str("<p>No known acquisition costs.</p>\n");
    } else {
        html.push_str(
            r#"<table>
<caption>Acquisition cost by currency</caption>
<thead><tr><th scope="col">Currency</th><th scope="col">Known purchases</th><th scope="col">Total</th></tr></thead>
<tbody>
"#,
        );
        for cost in costs {
            let minor = cost.total_minor;
            let amount = match cost.currency.as_str() {
                "USD" => format!("${}.{:02}", minor / 100, minor % 100),
                "JPY" => minor.to_string(),
                _ => format!("{minor} minor units"),
            };
            html.push_str(&format!(
                r#"<tr><th scope="row" class="purchase-values">{}</th><td>{}</td><td>{}</td></tr>
"#,
                text(&cost.currency),
                cost.known_purchases,
                amount
            ));
        }
        html.push_str("</tbody></table>\n");
    }
    html.push_str("</div><div>");
    let mean = mean_us_proof(inventory.total_proof_hundredths, *known_abv);
    html.push_str(&format!(
        r#"<table>
<caption>US proof</caption>
<thead><tr><th scope="col">Measure</th><th scope="col">Value</th></tr></thead>
<tbody>
<tr><th scope="row">Known proof</th><td>{known_abv}</td></tr>
<tr><th scope="row">Unknown proof</th><td>{unknown_abv}</td></tr>
<tr><th scope="row">Mean US proof</th><td>{mean}</td></tr>
</tbody></table>
</div></div>"#
    ));
    html
}

fn mean_us_proof(sum_hundredths: u128, count: u64) -> String {
    if count == 0 {
        return "Unavailable".into();
    }
    let count = u128::from(count);
    // Round half up using the remainder so we never have to add to the sum.
    let remainder = sum_hundredths % count;
    let rounded = sum_hundredths / count + u128::from(2 * remainder >= count);
    format!("{}.{:02}", rounded / 100, rounded % 100)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::analytics::CurrencyTotal;

    fn empty_inventory() -> InventoryTotals {
        InventoryTotals {
            sealed: 0,
            opened: 0,
            finished: 0,
            unknown_cost: 0,
            known_abv: 0,
            unknown_abv: 0,
            total_proof_hundredths: 0,
            costs: vec![],
        }
    }

    #[test]
    fn inventory_counts_and_total_use_exact_integers() {
        let html = render_totals(&InventoryTotals {
            sealed: u64::MAX,
            opened: 2,
            finished: 3,
            ..empty_inventory()
        });
        assert!(html.contains(r#"<dl class="inventory-totals" aria-label="Bottles by status">"#));
        for (label, value) in [
            ("Sealed", "18446744073709551615"),
            ("Opened", "2"),
            ("Finished", "3"),
            ("Total bottles", "18446744073709551620"),
        ] {
            assert!(html.contains(&format!("<dt>{label}</dt><dd>{value}</dd>")));
        }
    }

    #[test]
    fn usd_totals_show_dollars_and_two_cents_digits() {
        for (total_minor, expected) in [
            (0, "$0.00"),
            (5, "$0.05"),
            (4900, "$49.00"),
            (4905, "$49.05"),
        ] {
            let html = render_totals(&InventoryTotals {
                sealed: 1,
                costs: vec![CurrencyTotal {
                    currency: "USD".into(),
                    known_purchases: 1,
                    total_minor,
                }],
                ..empty_inventory()
            });
            assert!(html.contains(&format!("USD</th><td>1</td><td>{expected}</td>")));
        }
    }

    #[test]
    fn mixed_currency_minor_units_keep_zero_distinct_from_unknown() {
        let html = render_totals(&InventoryTotals {
            sealed: 5,
            unknown_cost: 1,
            known_abv: 1,
            unknown_abv: 4,
            costs: vec![
                CurrencyTotal {
                    currency: "GBP".into(),
                    known_purchases: 1,
                    total_minor: 4905,
                },
                CurrencyTotal {
                    currency: "JPY".into(),
                    known_purchases: 1,
                    total_minor: 0,
                },
                CurrencyTotal {
                    currency: "USD".into(),
                    known_purchases: 2,
                    total_minor: 2 * i64::MAX as u128,
                },
            ],
            ..empty_inventory()
        });
        assert!(html.contains("<caption>Acquisition cost by currency</caption>"));
        assert!(html.contains(r#"<th scope="col">Total</th>"#));
        assert!(
            html.contains(r#"class="purchase-values">GBP</th><td>1</td><td>4905 minor units</td>"#)
        );
        assert!(html.contains(r#"class="purchase-values">JPY</th><td>1</td><td>0</td>"#));
        assert!(html.contains(
            r#"class="purchase-values">USD</th><td>2</td><td>$184467440737095516.14</td>"#
        ));
        assert!(html.contains("Purchases with unknown cost: 1."));
        assert!(!html.contains("No known acquisition costs."));
        assert!(html.contains(r#"<th scope="row">Known proof</th><td>1</td>"#));
        assert!(html.contains(r#"<th scope="row">Unknown proof</th><td>4</td>"#));
        assert!(html.contains(r#"<th scope="row">Mean US proof</th><td>0.00</td>"#));
    }

    #[test]
    fn empty_inventory_and_missing_values_are_explicit() {
        let empty = render_totals(&empty_inventory());
        assert!(empty.contains("No bottles in this inventory."));
        assert!(empty.contains("<dt>Total bottles</dt><dd>0</dd>"));
        assert!(empty.contains("Purchases with unknown cost: 0."));
        let missing = render_totals(&InventoryTotals {
            opened: 1,
            unknown_cost: 1,
            unknown_abv: 1,
            ..empty_inventory()
        });
        assert!(!missing.contains("No bottles in this inventory."));
        assert!(missing.contains("Purchases with unknown cost: 1."));
        assert!(missing.contains(r#"<th scope="row">Known proof</th><td>0</td>"#));
        assert!(missing.contains(r#"<th scope="row">Unknown proof</th><td>1</td>"#));
        for html in [empty, missing] {
            assert!(html.contains("No known acquisition costs."));
            assert!(html.contains(r#"<th scope="row">Mean US proof</th><td>Unavailable</td>"#));
        }
    }

    #[test]
    fn mean_us_proof_rounds_to_nearest_hundredth_with_ties_up() {
        for (count, sum, expected) in [
            (3, 30_001, "100.00"),
            (3, 30_002, "100.01"),
            (2, 20_001, "100.01"),
            (2, 19_999, "100.00"),
        ] {
            let html = render_totals(&InventoryTotals {
                sealed: count + 1,
                known_abv: count,
                unknown_abv: 1,
                total_proof_hundredths: sum,
                ..empty_inventory()
            });
            assert!(html.contains(&format!(
                r#"<th scope="row">Mean US proof</th><td>{expected}</td>"#
            )));
        }
    }

    #[test]
    fn inventory_section_uses_scoped_headers_and_escaped_wrapping_text() {
        let html = render_totals(&InventoryTotals {
            sealed: 1,
            unknown_abv: 1,
            costs: vec![CurrencyTotal {
                currency: "A<&>\n\"B\"".into(),
                known_purchases: 1,
                total_minor: 2,
            }],
            ..empty_inventory()
        });
        assert!(html.starts_with("<section>\n<h2>Inventory</h2>"));
        assert!(html.ends_with("</section>"));
        assert_eq!(html.matches("<section").count(), 1);
        assert_eq!(html.matches("<table>\n<caption>").count(), 2);
        assert_eq!(html.matches(r#"<th scope="col">"#).count(), 5);
        assert_eq!(html.matches(r#"<th scope="row""#).count(), 4);
        assert_eq!(html.matches("<div><dt>").count(), 4);
        assert!(
            html.contains("<th scope=\"row\" class=\"purchase-values\">A&lt;&amp;&gt;\n\"B\"</th>")
        );
        assert!(!html.contains("A<&>"));
        for forbidden in ["<script", " style=", " href=", " src="] {
            assert!(!html.contains(forbidden));
        }
    }
}
