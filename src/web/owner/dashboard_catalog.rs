//! Category and distillery breakdowns for the private desktop dashboard.

use super::collection::text;
use crate::application::analytics::{AnalyticsSnapshot, Breakdown, CatalogGroups};
use std::fmt::Write as _;

/// Render the catalog counts section from a prepared analytics snapshot.
pub(super) fn render(report: &AnalyticsSnapshot) -> String {
    render_catalog(&report.catalog)
}

fn render_catalog(catalog: &CatalogGroups) -> String {
    let mut html = String::from(
        r#"<section class="dashboard-catalog" aria-labelledby="dashboard-catalog-heading">
<h2 id="dashboard-catalog-heading">Categories and distilleries</h2>"#,
    );
    if catalog.categories.top.is_empty() {
        html.push_str("<p>No known categories to display.</p>");
    }
    html.push_str(
        r#"<table><caption>Bottle counts by category</caption>
<thead><tr><th scope="col">Category</th><th scope="col">Bottles</th></tr></thead><tbody>"#,
    );
    // Compare against the largest shown category; the accompanying count is authoritative.
    let max = catalog
        .categories
        .top
        .iter()
        .map(|row| row.bottle_count)
        .max()
        .unwrap_or(1)
        .max(1);
    for row in &catalog.categories.top {
        let label = text(&row.category);
        let count = row.bottle_count;
        let _ = write!(
            html,
            r#"<tr><th scope="row" class="purchase-values">{label}</th><td>{count} <meter aria-hidden="true" min="0" max="{max}" value="{count}"></meter></td></tr>"#,
        );
    }
    finish_table(
        &mut html,
        &catalog.categories,
        "Other categories (outside the top 10)",
        "Unknown category",
    );

    if catalog.distilleries.top.is_empty() {
        html.push_str("<p>No known distilleries to display.</p>");
    }
    html.push_str(
        r#"<table><caption>Bottle counts by distillery</caption>
<thead><tr><th scope="col">Distillery</th><th scope="col">Bottles</th></tr></thead><tbody>"#,
    );
    for row in &catalog.distilleries.top {
        let name = text(&row.name);
        let id = u128::from_be_bytes(row.id);
        let count = row.bottle_count;
        let _ = write!(
            html,
            r#"<tr><th scope="row"><span class="purchase-values">{name}</span><br>ID: <code>{id:032x}</code></th><td>{count}</td></tr>"#,
        );
    }
    finish_table(
        &mut html,
        &catalog.distilleries,
        "Other distilleries (outside the top 10)",
        "Unknown distillery",
    );
    html.push_str("</section>");
    html
}

fn finish_table<T>(
    html: &mut String,
    groups: &Breakdown<T>,
    other: &'static str,
    unknown: &'static str,
) {
    let _ = write!(
        html,
        r#"</tbody><tfoot><tr><th scope="row">{other}</th><td>{}</td></tr>
<tr><th scope="row">{unknown}</th><td>{}</td></tr></tfoot></table>"#,
        groups.remaining_bottles, groups.unknown_bottles,
    );
}

#[cfg(test)]
mod tests {
    use super::render_catalog;
    use crate::application::analytics::{Breakdown, CatalogGroups, Category, Distillery};

    #[test]
    fn category_and_distillery_labels_are_inert_multiline_text() {
        let label = "<em>Rye</em> & \"Oak\"\nSecond  line";
        let html = render_catalog(&CatalogGroups {
            categories: Breakdown {
                top: vec![Category {
                    category: label.into(),
                    bottle_count: 2,
                }],
                remaining_bottles: 0,
                unknown_bottles: 0,
            },
            distilleries: Breakdown {
                top: vec![Distillery {
                    id: [0; 16],
                    name: label.into(),
                    bottle_count: 2,
                }],
                remaining_bottles: 0,
                unknown_bottles: 0,
            },
        });

        assert_eq!(html.matches("<section").count(), 1);
        assert!(html.ends_with("</section>"));
        assert!(html.contains("<h2"));
        assert!(html.contains("<caption>Bottle counts by category</caption>"));
        assert!(html.contains("<caption>Bottle counts by distillery</caption>"));
        assert!(html.contains(r#"<th scope="col">Category</th>"#));
        assert!(html.contains(r#"<th scope="col">Distillery</th>"#));
        assert_eq!(html.matches(r#"<th scope="col">Bottles</th>"#).count(), 2);
        assert!(html.contains(r#"<th scope="row" class="purchase-values">"#));
        assert!(html.contains(r#"<th scope="row"><span class="purchase-values">"#));
        assert_eq!(
            html.matches(
                "class=\"purchase-values\">&lt;em&gt;Rye&lt;/em&gt; &amp; \"Oak\"\nSecond  line<"
            )
            .count(),
            2
        );
        for forbidden in ["<em>", "<script", " style=", " href=", " src="] {
            assert!(
                !html.contains(forbidden),
                "unexpected {forbidden} in {html}"
            );
        }
    }

    #[test]
    fn preserves_ranked_ties_and_reports_tail_and_unknown_bottle_counts() {
        let mut categories = vec![
            Category {
                category: "Rye".into(),
                bottle_count: 5,
            },
            Category {
                category: "Malt".into(),
                bottle_count: 5,
            },
        ];
        categories.extend((3..=10).map(|rank| Category {
            category: format!("Category {rank:02}"),
            bottle_count: 2,
        }));
        let mut distilleries = vec![
            Distillery {
                id: 42_u128.to_be_bytes(),
                name: "Same name".into(),
                bottle_count: 4,
            },
            Distillery {
                id: [0xab; 16],
                name: "Same name".into(),
                bottle_count: 4,
            },
        ];
        distilleries.extend((3_u128..=10).map(|rank| Distillery {
            id: rank.to_be_bytes(),
            name: format!("Distillery {rank:02}"),
            bottle_count: 2,
        }));
        let html = render_catalog(&CatalogGroups {
            categories: Breakdown {
                top: categories,
                remaining_bottles: 2,
                unknown_bottles: 4,
            },
            distilleries: Breakdown {
                top: distilleries,
                remaining_bottles: 3,
                unknown_bottles: 5,
            },
        });

        assert!(html.find(">Rye</th>").unwrap() < html.find(">Malt</th>").unwrap());
        let first =
            "Same name</span><br>ID: <code>0000000000000000000000000000002a</code></th><td>4</td>";
        let second =
            "Same name</span><br>ID: <code>abababababababababababababababab</code></th><td>4</td>";
        assert!(html.find(first).unwrap() < html.find(second).unwrap());
        assert_eq!(html.matches("<meter ").count(), 10);
        assert_eq!(
            html.matches(
                r#"<td>5 <meter aria-hidden="true" min="0" max="5" value="5"></meter></td>"#
            )
            .count(),
            2
        );
        assert_eq!(
            html.matches(
                r#"<td>2 <meter aria-hidden="true" min="0" max="5" value="2"></meter></td>"#
            )
            .count(),
            8
        );
        for (label, count) in [
            ("Other categories (outside the top 10)", 2),
            ("Unknown category", 4),
            ("Other distilleries (outside the top 10)", 3),
            ("Unknown distillery", 5),
        ] {
            assert!(html.contains(&format!(r#"<th scope="row">{label}</th><td>{count}</td>"#)));
        }
    }

    #[test]
    fn explains_empty_breakdowns_and_shows_numeric_zero_alongside_unknowns() {
        for missing in [0, 2] {
            let html = render_catalog(&CatalogGroups {
                categories: Breakdown {
                    top: vec![],
                    remaining_bottles: 0,
                    unknown_bottles: missing,
                },
                distilleries: Breakdown {
                    top: vec![],
                    remaining_bottles: 0,
                    unknown_bottles: missing,
                },
            });

            assert!(html.contains("No known categories to display."));
            assert!(html.contains("No known distilleries to display."));
            assert!(html.contains(">Other categories (outside the top 10)</th><td>0</td>"));
            assert!(html.contains(&format!(">Unknown category</th><td>{missing}</td>")));
            assert!(html.contains(">Other distilleries (outside the top 10)</th><td>0</td>"));
            assert!(html.contains(&format!(">Unknown distillery</th><td>{missing}</td>")));
            assert!(!html.contains("<meter"));
        }
    }
}
