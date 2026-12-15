//! Read-only tasting analytics for the private owner dashboard.
use crate::application::analytics::{AnalyticsSnapshot, TastingTotals};

pub(super) fn render(report: &AnalyticsSnapshot) -> String {
    render_totals(&report.tastings)
}

fn render_totals(tastings: &TastingTotals) -> String {
    let mut html = String::from("<section><h2>Tastings</h2>");
    if tastings.note_count == 0 {
        html.push_str("<p>No tasting notes.</p>");
    }
    html.push_str(&format!(
        r#"<table><caption>Tasting note totals</caption>
<thead><tr><th scope="col">Measure</th><th scope="col">Notes</th></tr></thead>
<tbody><tr><th scope="row">Total</th><td>{}</td></tr>
<tr><th scope="row">Unrated</th><td>{}</td></tr>
<tr><th scope="row">Untagged</th><td>{}</td></tr></tbody></table>
<p>Unrated notes have no rating. Untagged notes have no flavor tags.</p>"#,
        tastings.note_count, tastings.unrated_count, tastings.untagged_count
    ));
    ratings(&mut html, tastings);
    flavors(&mut html, tastings);
    html.push_str("</section>");
    html
}

fn ratings(html: &mut String, tastings: &TastingTotals) {
    if !tastings.rating_histogram.iter().any(|&count| count > 0) {
        html.push_str("<p>No rated tasting notes.</p>");
        return;
    }
    html.push_str(
        r#"<table><caption>Rating distribution (tasting notes)</caption>
<thead><tr><th scope="col">Rating out of 10</th><th scope="col">Notes</th></tr></thead><tbody>"#,
    );
    for (tenths, count) in tastings.rating_histogram.iter().enumerate() {
        if *count > 0 {
            html.push_str(&format!(
                "<tr><th scope=\"row\">{}.{}</th><td>{count}</td></tr>",
                tenths / 10,
                tenths % 10
            ));
        }
    }
    html.push_str("</tbody></table>");
}

fn flavors(html: &mut String, tastings: &TastingTotals) {
    let Some(first) = tastings.top_flavors.first() else {
        html.push_str("<p>No flavor tags to show.</p>");
        return;
    };
    html.push_str(
        r#"<table><caption>Top flavor tags (tasting notes)</caption>
<thead><tr><th scope="col">Flavor tag</th><th scope="col">Notes</th></tr></thead><tbody>"#,
    );
    // The snapshot ranks tags by descending note count.
    let max = first.note_count;
    for flavor in &tastings.top_flavors {
        let tag = super::collection::text(&flavor.tag);
        let count = flavor.note_count;
        html.push_str(&format!(
            r#"<tr><th scope="row" class="purchase-values">{tag}</th><td>{count} <meter aria-hidden="true" min="0" max="{max}" value="{count}"></meter></td></tr>"#
        ));
    }
    html.push_str(&format!(
        "</tbody></table><p>{} omitted flavor tag occurrences (not tasting note counts).</p>",
        tastings.remaining_flavor_occurrences
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::analytics::{FlavorCount, TastingTotals};

    fn totals() -> TastingTotals {
        TastingTotals {
            note_count: 0,
            unrated_count: 0,
            untagged_count: 0,
            remaining_flavor_occurrences: 0,
            rating_histogram: [0; 101],
            top_flavors: vec![],
        }
    }

    #[test]
    fn empty_totals_are_explicit_and_tables_are_labelled() {
        let html = render_totals(&totals());
        assert!(html.contains("<h2>Tastings</h2>"));
        assert!(html.contains("No tasting notes"));
        assert!(html.contains("No rated tasting notes"));
        assert!(html.contains("No flavor tags"));
        assert!(html.contains("<caption>"));
        assert_eq!(html.matches("<table>").count(), 1);
        assert!(!html.contains("<tbody></tbody>"));
        assert!(html.contains("scope=\"col\""));
        assert!(html.contains("scope=\"row\""));
    }

    #[test]
    fn unrated_is_not_a_zero_rating_and_exact_tenths_are_shown() {
        let mut data = totals();
        data.note_count = 5;
        data.unrated_count = 2;
        data.untagged_count = 1;
        data.rating_histogram[0] = 1;
        data.rating_histogram[17] = 1;
        data.rating_histogram[100] = 1;
        let html = render_totals(&data);
        assert!(html.contains("Unrated</th><td>2</td>"));
        assert!(html.contains("Untagged</th><td>1</td>"));
        assert!(html.contains("0.0</th><td>1</td>"));
        assert!(html.contains("1.7</th><td>1</td>"));
        assert!(html.contains("10.0</th><td>1</td>"));
        assert!(!html.contains("0.1</th>"));
    }

    #[test]
    fn missing_ratings_do_not_create_a_zero_rating_bin() {
        let mut data = totals();
        data.note_count = 2;
        data.unrated_count = 2;
        let html = render_totals(&data);
        assert!(html.contains("Unrated</th><td>2</td>"));
        assert!(html.contains("No rated tasting notes"));
        assert!(!html.contains("0.0</th>"));
    }

    #[test]
    fn tags_are_inert_and_tail_is_occurrences_not_notes() {
        let mut data = totals();
        data.note_count = 4;
        data.top_flavors.push(FlavorCount {
            tag: "<img src=x onerror=alert(1)>\n& oak".into(),
            note_count: 3,
        });
        data.remaining_flavor_occurrences = 7;
        let html = render_totals(&data);
        assert!(html.contains("&lt;img src=x onerror=alert(1)&gt;\n&amp; oak"));
        assert!(!html.contains("<img"));
        assert!(html.contains("class=\"purchase-values\""));
        assert!(html.contains("aria-hidden=\"true\""));
        assert!(html.contains("7 omitted flavor tag occurrences"));
        assert!(!html.contains("<script"));
        assert!(!html.contains("style="));
    }
}
