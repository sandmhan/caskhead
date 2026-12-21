//! Printable view of the owner’s filtered collection.

use super::collection::text;
use crate::storage::print_selection::Label;
use std::fmt::Write as _;

/// Render the release-only projection, keeping one entry per matching bottle.
pub(super) fn render(labels: &[Label], desktop: bool) -> String {
    let instructions = if !desktop {
        "Use your browser’s Print command and check the preview. You can turn off browser headers and footers in the print settings."
    } else if cfg!(target_os = "linux") {
        "Press Ctrl+P to open the print dialog. Check the destination before printing or saving a PDF."
    } else {
        "This window shows a preview only. Use the separate browser service to print."
    };
    let mut html = format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Printable catalog · Caskhead</title>
<link rel="stylesheet" href="/owner/print.css">
<script src="/owner/history.js"></script></head>
<body><main>
<header class="screen-only cellar-header"><strong>Caskhead</strong></header>
<h1>Printable catalog</h1>
<div class="screen-only">
<p><a href="/owner/collection">Back to collection</a></p>
<p>{instructions}</p>
</div>
"#,
    );
    let count = labels.len();
    let noun = if count == 1 { "bottle" } else { "bottles" };
    let _ = writeln!(html, "<p>{count} matching {noun}.</p>");
    if labels.is_empty() {
        html.push_str("<p>No bottles match the current collection filters.</p>\n");
    } else {
        html.push_str("<ul class=\"catalog\" role=\"list\">\n");
        for label in labels {
            let name = text(&label.name);
            let brand = text(label.brand.as_deref().unwrap_or("Unknown"));
            let kind = text(label.kind.as_deref().unwrap_or("Unknown"));
            let _ = write!(
                html,
                r#"<li><h2 class="label-text">{name}</h2><dl><div><dt>Brand</dt><dd class="label-text">{brand}</dd></div><div><dt>Type</dt><dd class="label-text">{kind}</dd></div><div><dt>Alcohol by volume</dt><dd>"#,
            );
            match label.abv_bp {
                Some(bp) => {
                    let _ = write!(html, "{}.{:02}%", bp / 100, bp % 100);
                }
                None => html.push_str("Unknown"),
            }
            html.push_str("</dd></div></dl></li>\n");
        }
        html.push_str("</ul>\n");
    }
    html.push_str("</main></body></html>");
    html
}

#[cfg(test)]
mod tests {
    use super::render;
    use crate::storage::print_selection::Label;

    #[test]
    fn printable_catalog_contains_only_escaped_release_fields_and_local_chrome() {
        let label = Label {
            name: "<Sample>\n  & Rye".into(),
            brand: Some("A & <B>".into()),
            kind: Some("Malt > & <".into()),
            abv_bp: Some(0),
        };
        assert_eq!(
            render(&[label], false),
            r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Printable catalog · Caskhead</title>
<link rel="stylesheet" href="/owner/print.css">
<script src="/owner/history.js"></script></head>
<body><main>
<header class="screen-only cellar-header"><strong>Caskhead</strong></header>
<h1>Printable catalog</h1>
<div class="screen-only">
<p><a href="/owner/collection">Back to collection</a></p>
<p>Use your browser’s Print command and check the preview. You can turn off browser headers and footers in the print settings.</p>
</div>
<p>1 matching bottle.</p>
<ul class="catalog" role="list">
<li><h2 class="label-text">&lt;Sample&gt;
  &amp; Rye</h2><dl><div><dt>Brand</dt><dd class="label-text">A &amp; &lt;B&gt;</dd></div><div><dt>Type</dt><dd class="label-text">Malt &gt; &amp; &lt;</dd></div><div><dt>Alcohol by volume</dt><dd>0.00%</dd></div></dl></li>
</ul>
</main></body></html>"#,
        );
    }

    #[test]
    fn printable_catalog_keeps_duplicate_bottles_in_order_and_marks_unknowns() {
        let label = |name: &str, abv_bp| Label {
            name: name.into(),
            brand: None,
            kind: None,
            abv_bp,
        };
        let html = render(
            &[
                label("Repeat Rye", None),
                label("Other Malt", Some(4507)),
                label("Repeat Rye", None),
            ],
            false,
        );
        assert!(html.contains("<p>3 matching bottles.</p>"));
        let (_, list) = html
            .split_once("<ul class=\"catalog\" role=\"list\">\n")
            .unwrap();
        let (list, _) = list.split_once("</ul>").unwrap();
        let rows: Vec<_> = list.lines().collect();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0], rows[2]);
        assert!(rows[0].contains(">Repeat Rye</h2>"));
        for field in ["Brand", "Type"] {
            assert!(rows[0].contains(&format!(
                "<dt>{field}</dt><dd class=\"label-text\">Unknown</dd>"
            )));
        }
        assert!(rows[0].contains("<dt>Alcohol by volume</dt><dd>Unknown</dd>"));
        assert!(rows[1].contains(">Other Malt</h2>"));
        assert!(rows[1].contains("<dt>Alcohol by volume</dt><dd>45.07%</dd>"));
    }

    #[test]
    fn printable_catalog_shows_empty_count_without_an_empty_list() {
        let html = render(&[], false);
        assert!(html.contains("<p>0 matching bottles.</p>"));
        assert!(html.contains("<p>No bottles match the current collection filters.</p>"));
        assert!(!html.contains("<ul"));
    }

    #[test]
    fn desktop_instructions_change_only_the_screen_chrome() {
        let label = Label {
            name: "Sample Rye".into(),
            brand: None,
            kind: None,
            abv_bp: Some(4750),
        };
        let browser = render(std::slice::from_ref(&label), false);
        let desktop = render(&[label], true);
        let start = "<div class=\"screen-only\">\n";
        let (browser_before, browser_rest) = browser.split_once(start).unwrap();
        let (browser_chrome, browser_after) = browser_rest.split_once("</div>\n").unwrap();
        let (before, rest) = desktop.split_once(start).unwrap();
        let (chrome, after) = rest.split_once("</div>\n").unwrap();
        if cfg!(target_os = "linux") {
            assert!(chrome.contains("Press Ctrl+P to open the print dialog."));
        } else {
            assert!(chrome.contains("This window shows a preview only."));
            assert!(!chrome.contains("Ctrl+P"));
        }
        assert!(!chrome.contains("browser’s Print command"));
        assert!(!before.contains("Ctrl+P"));
        assert!(!after.contains("Ctrl+P"));
        assert!(browser_chrome.contains("browser’s Print command"));
        assert_eq!((before, after), (browser_before, browser_after));
    }

    #[test]
    fn printable_catalog_styles_hide_only_screen_chrome_in_print_and_wrap_labels() {
        let css = include_str!("print.css");
        let (screen, paper) = css.split_once("@media print {").unwrap();
        let rule = |source: &'static str, selector: &str| -> &'static str {
            let (_, rest) = source.split_once(selector).unwrap();
            rest.split_once('}').unwrap().0
        };
        assert!(rule(screen, "a:focus-visible {").contains("outline:"));
        assert!(rule(screen, ".label-text {").contains("white-space: break-spaces;"));
        assert!(rule(screen, ".label-text {").contains("overflow-wrap: anywhere;"));
        assert!(rule(paper, ".screen-only {").contains("display: none;"));
        assert_eq!(paper.matches("display: none").count(), 1);
        assert!(rule(paper, ".catalog > li {").contains("break-inside: avoid;"));
    }
}
