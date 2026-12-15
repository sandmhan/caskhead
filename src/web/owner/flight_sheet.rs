//! Read-only participant score sheet for a host-operated display.

use crate::domain::BlindSheet;
use std::fmt::Write as _;

/// Render only anonymous slot ordinals and scores, without navigation or controls.
pub(super) fn render(sheet: &BlindSheet) -> String {
    let mut html = String::from(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Blind flight score sheet</title>
<link rel="stylesheet" href="/owner/collection.css">
<script src="/owner/history.js"></script></head>
<body><main class="dashboard">
<h1>Blind flight score sheet</h1>
<p>Match each numbered glass to its slot below. Scores are out of 10. Slots marked Not scored have no recorded score.</p>
<table><caption>Scores by slot</caption>
<thead><tr><th scope="col">Slot</th><th scope="col">Score</th></tr></thead>
<tbody>
"#,
    );
    for (index, score) in sheet.scores().iter().enumerate() {
        let slot = index + 1;
        let _ = write!(html, r#"<tr><th scope="row">{slot}</th><td>"#);
        match score {
            Some(score) => {
                let _ = write!(html, "{score}");
            }
            None => html.push_str("Not scored"),
        }
        html.push_str("</td></tr>\n");
    }
    html.push_str("</tbody></table>\n</main></body></html>");
    html
}

#[cfg(test)]
mod tests {
    use super::render;
    use crate::domain::{BlindSheet, Rating};

    #[test]
    fn document_contains_only_the_allowed_markup_and_anonymous_scores() {
        let mut sheet = BlindSheet::new(4).unwrap();
        assert!(sheet.set_score(1, Some(Rating::from_tenths(0).unwrap())));
        assert!(sheet.set_score(3, Some(Rating::from_tenths(75).unwrap())));
        assert!(sheet.set_score(4, Some(Rating::from_tenths(100).unwrap())));

        // Compare the whole document: private data in attributes, comments,
        // hidden elements, scripts, or extra URLs must also fail this test.
        assert_eq!(
            render(&sheet),
            r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Blind flight score sheet</title>
<link rel="stylesheet" href="/owner/collection.css">
<script src="/owner/history.js"></script></head>
<body><main class="dashboard">
<h1>Blind flight score sheet</h1>
<p>Match each numbered glass to its slot below. Scores are out of 10. Slots marked Not scored have no recorded score.</p>
<table><caption>Scores by slot</caption>
<thead><tr><th scope="col">Slot</th><th scope="col">Score</th></tr></thead>
<tbody>
<tr><th scope="row">1</th><td>0.0</td></tr>
<tr><th scope="row">2</th><td>Not scored</td></tr>
<tr><th scope="row">3</th><td>7.5</td></tr>
<tr><th scope="row">4</th><td>10.0</td></tr>
</tbody></table>
</main></body></html>"#,
        );
    }

    #[test]
    fn renders_every_slot_in_order_at_both_sheet_size_limits() {
        for count in [2, 24] {
            let mut sheet = BlindSheet::new(count).unwrap();
            assert!(sheet.set_score(count, Some(Rating::from_tenths(1).unwrap())));
            let html = render(&sheet);
            let (_, body) = html.split_once("<tbody>\n").unwrap();
            let (body, _) = body.split_once("</tbody>").unwrap();
            assert_eq!(body.lines().count(), count);
            for (index, row) in body.lines().enumerate() {
                let slot = index + 1;
                let score = if slot == count { "0.1" } else { "Not scored" };
                assert_eq!(
                    row,
                    format!(r#"<tr><th scope="row">{slot}</th><td>{score}</td></tr>"#),
                );
            }
        }
    }
}
