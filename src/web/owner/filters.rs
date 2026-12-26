//! Session-only filters: keep search terms and exact bottle IDs out of URLs.
use super::{Reply, Shared, authenticate, bottle_id::BottleIds, collection::text, entry};
use crate::domain::{BottleId, BottleStatus, CollectionQuery, CollectionSort};
use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect},
};
use constant_time_eq::constant_time_eq;
use serde::Deserialize;
use std::time::Instant;

pub(super) const PATH: &str = "/owner/filters";

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("filters.js"),
    )
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Form {
    Reset {
        csrf: String,
        clear: bool,
    },
    Apply {
        csrf: String,
        search: String,
        kind: String,
        location: String,
        tag: String,
        #[serde(default)]
        bottle_id: String,
        status: String,
        sort: String,
        archived: bool,
    },
}

fn optional(value: String) -> Option<String> {
    (!value.is_empty()).then_some(value)
}

impl Form {
    fn query(self, expected: &str) -> Result<CollectionQuery, StatusCode> {
        let (Self::Reset { csrf, .. } | Self::Apply { csrf, .. }) = &self;
        if !constant_time_eq(csrf.as_bytes(), expected.as_bytes()) {
            return Err(StatusCode::FORBIDDEN);
        }
        let invalid = StatusCode::UNPROCESSABLE_ENTITY;
        let Self::Apply {
            search,
            kind,
            location,
            tag,
            bottle_id,
            status,
            sort,
            archived,
            ..
        } = self
        else {
            return match self {
                Self::Reset { clear: true, .. } => Ok(CollectionQuery::default()),
                _ => Err(invalid),
            };
        };
        // Textareas normalize CR and CRLF to LF. Reject values that cannot round-trip.
        if [&search, &kind, &location, &tag]
            .iter()
            .any(|s| s.contains('\r'))
        {
            return Err(invalid);
        }
        let query = CollectionQuery {
            search,
            kind: optional(kind),
            location: optional(location),
            tag: optional(tag),
            bottle_id: match bottle_id.as_str() {
                "" => None,
                value if value.bytes().any(|b| b.is_ascii_uppercase()) => return Err(invalid),
                value => Some(BottleId(entry::identifier(value)?)),
            },
            status: match status.as_str() {
                "" => None,
                "opened" => Some(BottleStatus::Opened),
                "sealed" => Some(BottleStatus::Sealed),
                "finished" => Some(BottleStatus::Finished),
                _ => return Err(invalid),
            },
            sort: match sort.as_str() {
                "name" => CollectionSort::Name,
                "newest" => CollectionSort::PurchaseNewest,
                "remaining" => CollectionSort::RemainingLeast,
                _ => return Err(invalid),
            },
            include_archived: archived,
            ..Default::default()
        };
        query.validate().map_err(|_| invalid)?;
        Ok(query)
    }
}

pub(super) async fn apply(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Reply {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let now = Instant::now();
    let owner = authenticate(&mut access, &headers, now)?;
    let form: Form = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let query = form.query(&owner.csrf)?;
    // Candidate tabs compare and apply under the same session lock. Legacy
    // forms do not send this precondition and retain their existing contract.
    #[cfg(feature = "owner-ui")]
    if headers.contains_key("x-caskhead-filters") {
        let expected = super::unique(
            &headers,
            header::HeaderName::from_static("x-caskhead-filters"),
        )
        .ok_or(StatusCode::BAD_REQUEST)?;
        if expected != owner.filter_version.to_string() {
            return Err(StatusCode::CONFLICT);
        }
    }
    owner.filters = query;
    // Even a reset invalidates export controls in other tabs.
    owner.filter_version += 1;
    owner.last = now;
    Ok(Redirect::to("/owner/collection").into_response())
}

fn input(value: &str) -> String {
    text(value).replace('"', "&quot;")
}

fn selected(on: bool) -> &'static str {
    if on { " selected" } else { "" }
}

fn checked(on: bool) -> &'static str {
    if on { " checked" } else { "" }
}

fn applied_filters(query: &CollectionQuery) -> String {
    let status = query.status.map(|status| match status {
        BottleStatus::Sealed => "Sealed",
        BottleStatus::Opened => "Opened",
        BottleStatus::Finished => "Finished",
    });
    let sort = match query.sort {
        CollectionSort::Name => None,
        CollectionSort::PurchaseNewest => Some("Newest purchase"),
        CollectionSort::RemainingLeast => Some("Least remaining"),
    };
    let mut items = String::new();
    for (label, value) in [
        ("Search", Some(query.search.as_str())),
        ("Type", query.kind.as_deref()),
        ("Location", query.location.as_deref()),
        ("Tag", query.tag.as_deref()),
        ("Status", status),
        ("Sort", sort),
    ] {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            items.push_str(&format!(
                r#"<li class="filter-chip">{label}: {}</li>"#,
                text(value)
            ));
        }
    }
    if let Some(id) = query.bottle_id {
        let reference = BottleIds::new([id.0]).disclosure(id.0, None);
        items.push_str(&format!(r#"<li class="filter-chip">{reference}</li>"#));
    }
    if query.include_archived {
        items.push_str(r#"<li class="filter-chip">Include archived bottles</li>"#);
    }
    if items.is_empty() {
        return items;
    }
    // Keep list semantics in WebKit even when CSS removes the markers.
    format!(
        r#"<p id="applied-filters-label"><strong>Applied filters</strong></p>
<ul class="applied-filters" role="list" aria-labelledby="applied-filters-label">{items}</ul>
"#
    )
}

/// Render the applied query used for these results, independently of form drafts.
pub(super) fn controls(query: &CollectionQuery, csrf: &str) -> String {
    let bottle_id = query.bottle_id.map_or_else(String::new, |id| {
        format!("{:032x}", u128::from_be_bytes(id.0))
    });
    let applied = applied_filters(query);
    let tag = text(query.tag.as_deref().unwrap_or_default());
    // HTML drops one LF after each textarea start tag; supply it explicitly so
    // a leading LF in the applied filter survives parsing.
    format!(
        r#"{applied}<form method="post" action="/owner/filters" autocomplete="off" role="search" aria-label="Collection search">
<input type="hidden" name="csrf" value="{csrf}">
<fieldset class="cellar-filter"><legend>Filter and sort</legend>
<div class="cellar-search"><label for="filter-search">Search name or brand</label>
<textarea id="filter-search" name="search" rows="1" data-max-bytes="512">
{}</textarea></div>
<button type="submit">Apply filters</button>
<details class="cellar-advanced">
<summary>Advanced filters</summary>
<div class="fields">
<div><label for="filter-kind">Type</label>
<textarea id="filter-kind" name="kind" rows="2" data-max-bytes="512">
{}</textarea></div>
<div><label for="filter-location">Location</label>
<textarea id="filter-location" name="location" rows="2" data-max-bytes="512">
{}</textarea></div>
<div><label for="filter-tag">Tag</label><textarea id="filter-tag" name="tag" data-max-bytes="64" rows="2">
{tag}</textarea></div>
<div><label for="filter-bottle-id">Bottle ID</label>
<div id="filter-bottle-id-hint">Enter the exact full Bottle ID (32 lowercase hex digits). Select Include archived bottles to find an archived bottle.</div>
<textarea id="filter-bottle-id" name="bottle_id" rows="1" data-max-bytes="32" aria-describedby="filter-bottle-id-hint" spellcheck="false">
{bottle_id}</textarea></div>
<label>Status<select name="status">
<option value=""{}>Any status</option><option value="sealed"{}>Sealed</option>
<option value="opened"{}>Opened</option><option value="finished"{}>Finished</option></select></label>
</div>
<fieldset class="sort"><legend>Sort by</legend>
<label><input type="radio" name="sort" value="name"{}> Release name</label>
<label><input type="radio" name="sort" value="newest"{}> Newest purchase</label>
<label><input type="radio" name="sort" value="remaining"{}> Least remaining</label>
</fieldset>
<label class="archive"><input type="checkbox" name="archived"{}> Include archived bottles</label>
<button type="submit">Apply filters</button></details>
<button type="submit" name="clear" formnovalidate>Clear filters</button>
</fieldset>
<p id="filter-progress" role="status" tabindex="-1"></p>
<p id="filter-error" role="alert" tabindex="-1"></p></form>"#,
        input(&query.search),
        input(query.kind.as_deref().unwrap_or_default()),
        input(query.location.as_deref().unwrap_or_default()),
        selected(query.status.is_none()),
        selected(query.status == Some(BottleStatus::Sealed)),
        selected(query.status == Some(BottleStatus::Opened)),
        selected(query.status == Some(BottleStatus::Finished)),
        checked(query.sort == CollectionSort::Name),
        checked(query.sort == CollectionSort::PurchaseNewest),
        checked(query.sort == CollectionSort::RemainingLeast),
        checked(query.include_archived)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTTLE_ID: &str = "0001a2b3c4d5e6f708192a3b4c5d6e7f";

    fn apply_body(extra: &str) -> String {
        format!(
            r#"{{"csrf":"test","search":"Sample","kind":"Rye","location":"Shelf","tag":"Gift","status":"opened","sort":"remaining","archived":true{extra}}}"#
        )
    }

    fn submitted_query(body: &str, csrf: &str) -> Result<CollectionQuery, StatusCode> {
        serde_json::from_str::<Form>(body)
            .map_err(|_| StatusCode::BAD_REQUEST)?
            .query(csrf)
    }

    #[test]
    fn bottle_id_apply_is_optional_and_combines_with_other_filters() {
        let omitted = submitted_query(&apply_body(""), "test").unwrap();
        assert_eq!(omitted.bottle_id, None);
        assert_eq!(
            submitted_query(&apply_body(r#", "bottle_id":"""#), "test"),
            Ok(omitted.clone())
        );
        assert_eq!(
            submitted_query(
                &apply_body(&format!(r#", "bottle_id":"{BOTTLE_ID}""#)),
                "test"
            ),
            Ok(CollectionQuery {
                bottle_id: Some(BottleId(
                    0x0001a2b3c4d5e6f708192a3b4c5d6e7fu128.to_be_bytes()
                )),
                ..omitted
            })
        );
        let zero = submitted_query(
            &apply_body(r#", "bottle_id":"00000000000000000000000000000000""#),
            "test",
        )
        .unwrap();
        assert_eq!(zero.bottle_id, Some(BottleId([0; 16])));
    }

    #[test]
    fn bottle_id_rejects_inexact_values_without_trimming() {
        for id in [
            BOTTLE_ID[1..].to_owned(),
            BOTTLE_ID.to_ascii_uppercase(),
            format!("{BOTTLE_ID}0"),
            format!(" {BOTTLE_ID}"),
            format!("{BOTTLE_ID}\n"),
            format!("{}g", &BOTTLE_ID[..31]),
            "0001a2b3-c4d5-e6f7-0819-2a3b4c5d6e7f".into(),
            " ".into(),
        ] {
            let encoded = serde_json::to_string(&id).unwrap();
            assert_eq!(
                submitted_query(&apply_body(&format!(r#", "bottle_id":{encoded}"#)), "test"),
                Err(StatusCode::UNPROCESSABLE_ENTITY),
                "accepted {id:?}"
            );
        }
    }

    #[test]
    fn bottle_id_keeps_clear_and_apply_strict_and_csrf_checked() {
        for extra in [
            r#", "bottle_id":null"#,
            r#", "bottle_id":123"#,
            r#", "bottle_id":"", "bottle_id":"""#,
            r#", "bottle_id":"", "clear":true"#,
            r#", "bottle_id":"", "unknown":"""#,
        ] {
            assert_eq!(
                submitted_query(&apply_body(extra), "test"),
                Err(StatusCode::BAD_REQUEST),
                "accepted {extra}"
            );
        }
        assert_eq!(
            submitted_query(r#"{"csrf":"test","clear":true,"bottle_id":""}"#, "test"),
            Err(StatusCode::BAD_REQUEST)
        );
        assert_eq!(
            submitted_query(&apply_body(r#", "bottle_id":"bad""#), "wrong"),
            Err(StatusCode::FORBIDDEN)
        );
        assert_eq!(
            submitted_query(r#"{"csrf":"test","clear":true}"#, "test"),
            Ok(CollectionQuery::default())
        );
    }

    #[test]
    fn bottle_id_control_in_advanced_filters_shows_exact_applied_id() {
        for id in [None, Some(BottleId([0; 16]))] {
            let html = controls(
                &CollectionQuery {
                    bottle_id: id,
                    ..Default::default()
                },
                "test",
            );
            let (_, advanced) = html
                .split_once("<summary>Advanced filters</summary>")
                .unwrap();
            let (advanced, _) = advanced.split_once("</details>").unwrap();
            assert!(advanced.contains(r#"<label for="filter-bottle-id">Bottle ID</label>"#));
            assert!(advanced.contains("exact full Bottle ID"));
            assert!(advanced.contains("Include archived bottles to find an archived bottle"));
            let (_, field) = advanced
                .split_once(r#"<textarea id="filter-bottle-id" name="bottle_id" "#)
                .unwrap();
            let (attributes, value) = field.split_once('>').unwrap();
            assert!(attributes.contains(r#"rows="1""#));
            assert!(attributes.contains(r#"data-max-bytes="32""#));
            assert!(attributes.contains(r#"aria-describedby="filter-bottle-id-hint""#));
            assert!(!attributes.contains("maxlength"));
            let expected = if id.is_some() {
                "00000000000000000000000000000000"
            } else {
                ""
            };
            assert_eq!(
                value.split_once("</textarea>").unwrap().0,
                format!("\n{expected}")
            );
            if id.is_some() {
                let chip = chips(&html);
                assert!(chip.starts_with(r#"<li class="filter-chip"><details class="bottle-id-reference"><summary>Bottle ID: …000000</summary>"#));
                assert!(chip.contains(&format!(
                    r#"<p class="bottle-id">Bottle ID: {expected}</p>"#
                )));
                assert!(chip.ends_with("</details></li>"));
            } else {
                assert!(!html.contains("Applied filters"));
            }
        }
    }

    #[test]
    fn filter_feedback_is_focusable_and_outside_disabled_controls() {
        let html = controls(&CollectionQuery::default(), "test");
        let (_, form) = html.split_once("<form ").unwrap();
        let (inside_form, _) = form.split_once("</form>").unwrap();
        let (controls, feedback) = inside_form.rsplit_once("</fieldset>").unwrap();
        assert!(controls.contains(r#"<label for="filter-tag">Tag</label>"#));
        assert!(controls.contains(r#"id="filter-tag" name="tag""#));
        assert_eq!(
            feedback.trim(),
            concat!(
                r#"<p id="filter-progress" role="status" tabindex="-1"></p>"#,
                "\n",
                r#"<p id="filter-error" role="alert" tabindex="-1"></p>"#,
            )
        );
        assert_eq!(inside_form.matches("id=\"filter-progress\"").count(), 1);
        assert_eq!(inside_form.matches("id=\"filter-error\"").count(), 1);
    }

    #[test]
    fn multiline_filters_render_labelled_textareas_with_exact_escaped_values() {
        let query = CollectionQuery {
            search: "\nBrand\n\"</textarea>&lt;".into(),
            kind: Some("Rye\n<sample>".into()),
            location: Some("\n\nShelf\nA\n".into()),
            ..Default::default()
        };
        let html = controls(&query, "test");
        for (name, label, escaped) in [
            (
                "search",
                "Search name or brand",
                "\nBrand\n&quot;&lt;/textarea&gt;&amp;lt;",
            ),
            ("kind", "Type", "Rye\n&lt;sample&gt;"),
            ("location", "Location", "\n\nShelf\nA\n"),
        ] {
            let id = format!("filter-{name}");
            assert!(html.contains(&format!(r#"<label for="{id}">{label}</label>"#)));
            let (_, field) = html
                .split_once(&format!(r#"<textarea id="{id}" name="{name}" "#))
                .unwrap();
            let (attributes, field) = field.split_once('>').unwrap();
            assert!(attributes.contains(r#"data-max-bytes="512""#));
            assert!(!attributes.contains("maxlength"));
            // The parser discards one LF immediately after the start tag.
            assert_eq!(
                field.split_once("</textarea>").unwrap().0,
                format!("\n{escaped}")
            );
        }
    }

    #[test]
    fn multiline_filters_apply_exact_lf_at_the_byte_limit() {
        let search = format!("\n{}a\nb", "é".repeat(254));
        assert_eq!(search.len(), 512);
        let query = filter_query(&search, "Rye\nSample", "\nShelf\nA", "").unwrap();
        assert_eq!(query.search, search);
        assert_eq!(query.kind.as_deref(), Some("Rye\nSample"));
        assert_eq!(query.location.as_deref(), Some("\nShelf\nA"));
    }

    #[test]
    fn multiline_filters_reject_cr_crlf_blank_and_overlong_values_in_each_field() {
        let too_long = format!("{}\n", "é".repeat(256));
        for (index, name) in ["search", "kind", "location"].into_iter().enumerate() {
            for value in ["A\rB", "A\r\nB", "\n \n", &too_long] {
                let mut values = ["valid"; 3];
                values[index] = value;
                assert_eq!(
                    filter_query(values[0], values[1], values[2], ""),
                    Err(StatusCode::UNPROCESSABLE_ENTITY),
                    "{name} accepted {value:?}"
                );
            }
        }
    }

    fn chips(html: &str) -> &str {
        html.split_once(
            r#"<ul class="applied-filters" role="list" aria-labelledby="applied-filters-label">"#,
        )
        .unwrap()
        .1
        .split_once("</ul>")
        .unwrap()
        .0
    }

    fn filter_query(
        search: &str,
        kind: &str,
        location: &str,
        tag: &str,
    ) -> Result<CollectionQuery, StatusCode> {
        Form::Apply {
            csrf: "test".into(),
            search: search.into(),
            kind: kind.into(),
            location: location.into(),
            tag: tag.into(),
            bottle_id: String::new(),
            status: "".into(),
            sort: "name".into(),
            archived: false,
        }
        .query("test")
    }

    #[test]
    fn tag_filter_preserves_lf_and_counts_it_in_the_byte_limit() {
        let limit = format!("\n{}\n", "é".repeat(31));
        for tag in ["Oak\nRye", limit.as_str()] {
            assert_eq!(
                filter_query("", "", "", tag).unwrap().tag.as_deref(),
                Some(tag)
            );
        }
        assert_eq!(filter_query("", "", "", "").unwrap().tag, None);
        for invalid in [format!("{limit}x"), " \n\t".into(), "Oak\0Rye".into()] {
            assert_eq!(
                filter_query("", "", "", &invalid),
                Err(StatusCode::UNPROCESSABLE_ENTITY)
            );
        }
    }

    #[test]
    fn tag_filter_rejects_cr_and_crlf() {
        for newline in ["Oak\rRye", "Oak\r\nRye"] {
            assert_eq!(
                filter_query("", "", "", newline),
                Err(StatusCode::UNPROCESSABLE_ENTITY)
            );
        }
    }

    fn tag_textarea(html: &str) -> (&str, &str) {
        let (_, control) = html
            .split_once(r#"<label for="filter-tag">Tag</label><textarea "#)
            .unwrap();
        let (attributes, contents) = control.split_once('>').unwrap();
        (attributes, contents.split_once("</textarea>").unwrap().0)
    }

    #[test]
    fn tag_textarea_keeps_leading_and_internal_lf_after_html_parsing() {
        for tag in ["", "Oak\nRye", "\nOak\nRye\n"] {
            let query = CollectionQuery {
                tag: optional(tag.into()),
                ..Default::default()
            };
            let html = controls(&query, "test");
            let (attributes, contents) = tag_textarea(&html);
            assert!(attributes.contains(r#"id="filter-tag" name="tag" data-max-bytes="64""#));
            assert!(!attributes.contains("maxlength"));
            // The HTML parser drops the first LF after the textarea start tag.
            assert_eq!(contents.strip_prefix('\n').unwrap(), tag);
        }
    }

    #[test]
    fn tag_textarea_escapes_closing_tags_and_character_references() {
        let tag = "Oak\n</TeXtArEa><b>&lt;";
        let query = CollectionQuery {
            tag: Some(tag.into()),
            ..Default::default()
        };
        let html = controls(&query, "test");
        assert!(!html.contains("<b>"));
        assert_eq!(
            tag_textarea(&html).1.strip_prefix('\n').unwrap(),
            "Oak\n&lt;/TeXtArEa&gt;&lt;b&gt;&amp;lt;"
        );
    }

    #[test]
    fn applied_filter_chips_summarize_the_combined_query() {
        let query = CollectionQuery {
            search: "Sample".into(),
            kind: Some("Rye".into()),
            location: Some("Shelf 2".into()),
            tag: Some("Gift".into()),
            bottle_id: Some(BottleId([0xab; 16])),
            status: Some(BottleStatus::Opened),
            sort: CollectionSort::RemainingLeast,
            include_archived: true,
            page: 2,
            ..Default::default()
        };
        let html = controls(&query, "test");
        let (summary, _) = html.split_once("<form").unwrap();
        assert!(summary.contains(r#"id="applied-filters-label"><strong>Applied filters</strong>"#));
        let (fields, bottle) = chips(summary)
            .split_once(r#"<li class="filter-chip"><details class="bottle-id-reference">"#)
            .unwrap();
        assert_eq!(
            fields,
            concat!(
                r#"<li class="filter-chip">Search: Sample</li>"#,
                r#"<li class="filter-chip">Type: Rye</li>"#,
                r#"<li class="filter-chip">Location: Shelf 2</li>"#,
                r#"<li class="filter-chip">Tag: Gift</li>"#,
                r#"<li class="filter-chip">Status: Opened</li>"#,
                r#"<li class="filter-chip">Sort: Least remaining</li>"#,
            )
        );
        assert!(bottle.starts_with("<summary>Bottle ID: …ababab</summary>"));
        assert!(
            bottle.ends_with(
                r#"</details></li><li class="filter-chip">Include archived bottles</li>"#
            )
        );
    }

    #[test]
    fn applied_filter_chips_omit_defaults_and_disappear_on_clear() {
        let query = CollectionQuery {
            sort: CollectionSort::PurchaseNewest,
            ..Default::default()
        };
        assert_eq!(
            chips(&controls(&query, "test")),
            r#"<li class="filter-chip">Sort: Newest purchase</li>"#
        );
        let cleared = Form::Reset {
            csrf: "test".into(),
            clear: true,
        }
        .query("test")
        .unwrap();
        for query in [
            CollectionQuery::default(),
            CollectionQuery {
                page: 2,
                ..Default::default()
            },
            cleared,
        ] {
            let html = controls(&query, "test");
            assert!(!html.contains("applied-filters"));
            assert!(html.contains("Clear filters"));
        }
    }

    #[test]
    fn applied_filter_chips_escape_all_user_text() {
        let value = r#""<Rye> &amp; 'Gift'"#;
        let query = CollectionQuery {
            search: value.into(),
            kind: Some(value.into()),
            location: Some(value.into()),
            tag: Some(value.into()),
            ..Default::default()
        };
        let html = controls(&query, "test");
        let summary = chips(&html);
        for label in ["Search", "Type", "Location", "Tag"] {
            assert!(summary.contains(&format!(
                r#"<li class="filter-chip">{label}: "&lt;Rye&gt; &amp;amp; 'Gift'</li>"#
            )));
        }
        assert!(!summary.contains(value));
    }
}
