//! Bounded, read-only collection pages. Only page numbers go into URLs.
use super::{
    Access, Reply, Shared, authenticate, bottle_id::BottleIds, convert, entry, filters, wish,
};
use crate::{
    application,
    domain::{BottleStatus, CollectionPage, CollectionQuery},
};
use axum::{
    Extension,
    extract::State,
    http::{HeaderMap, StatusCode, Uri, header},
    response::{Html, IntoResponse},
};
use sqlx::SqlitePool;
use std::time::Instant;

pub(super) async fn style() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        if crate::web::candidate() {
            concat!(
                include_str!("collection.css"),
                include_str!("../palette.css"),
                include_str!("workspace.css")
            )
        } else {
            include_str!("collection.css")
        },
    )
}

pub(super) fn number(uri: &Uri) -> Option<u32> {
    if uri.path() == "/owner/collection" {
        return Some(1);
    }
    let raw = uri.path().rsplit('/').next()?;
    raw.parse::<u32>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == raw)
}

pub(super) async fn page(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    uri: Uri,
) -> Reply {
    #[cfg(feature = "owner-ui")]
    let projection = uri.path().starts_with("/owner/ui/collection/");
    #[cfg(feature = "owner-ui")]
    if projection {
        super::authorize_read(&state, &headers)?;
    }
    let (mut query, filter_version, desktop) = {
        let mut access = state
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let desktop = matches!(*access, Access::Desktop { .. });
        let owner = authenticate(&mut access, &headers, Instant::now())?;
        (owner.filters.clone(), owner.filter_version, desktop)
    };
    let failure = |status: StatusCode, title| {
        #[cfg(feature = "owner-ui")]
        if projection {
            return status.into_response();
        }
        problem(status, title, desktop)
    };
    // The candidate's editor and CSV handoff must not quietly switch to a
    // different tab's selection. The ordinary recovery link stays unversioned.
    #[cfg(feature = "owner-ui")]
    if let Some(path) = uri.path().strip_prefix("/owner/ui/actions/")
        && path.split('/').next() != Some(filter_version.to_string().as_str())
    {
        return Ok(failure(StatusCode::CONFLICT, "Collection filters changed"));
    }
    let Some(page) = number(&uri) else {
        return Ok(failure(StatusCode::BAD_REQUEST, "Invalid page number"));
    };
    query.page = page;
    let result = application::collection(&pool, &query).await;
    // Recheck after I/O even on storage errors. Sign-out or expiry takes precedence.
    let csrf = {
        let mut access = state
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let now = Instant::now();
        let owner = authenticate(&mut access, &headers, now)?;
        if owner.filter_version != filter_version {
            return Ok(failure(StatusCode::CONFLICT, "Collection filters changed"));
        }
        owner.last = now;
        owner.csrf.clone()
    };
    match result {
        #[cfg(feature = "owner-ui")]
        Ok(items) if projection => super::ui::project(&query, filter_version, items),
        Ok(items) => {
            let html = render(
                &query,
                filter_version,
                &csrf,
                items,
                &entry::draft::<16>()?,
                desktop,
                desktop && cfg!(target_os = "macos"),
            )?;
            Ok(super::collection_html(html, desktop, uri.path()).into_response())
        }
        Err(_) => Ok(failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Collection unavailable",
        )),
    }
}

pub(super) fn timed_out(desktop: bool) -> axum::response::Response {
    problem(StatusCode::REQUEST_TIMEOUT, "Collection timed out", desktop)
}

fn settings_label(desktop: bool) -> &'static str {
    if desktop {
        "Desktop settings"
    } else {
        "Owner session"
    }
}

pub(super) fn problem(
    status: StatusCode,
    title: &'static str,
    desktop: bool,
) -> axum::response::Response {
    let owner_label = settings_label(desktop);
    let html = format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Caskhead</title>
<link rel="stylesheet" href="/owner/collection.css"></head>
<body><main class="session"><h1>{title}</h1>
<p><a href="/owner/collection">Try the first page</a></p>
<p><a href="/owner">{owner_label}</a></p>
</main></body></html>"#
    );
    (status, Html(html)).into_response()
}

// User text goes exclusively in text nodes, never in markup or URLs.
pub(super) fn text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn render(
    query: &CollectionQuery,
    filter_version: u64,
    csrf: &str,
    results: CollectionPage,
    draft: &str,
    desktop: bool,
    native_files_unavailable: bool,
) -> Result<String, StatusCode> {
    let owner_label = settings_label(desktop);
    // The macOS preview has no file picker. Keep this a presentation choice.
    let import_link = if native_files_unavailable {
        ""
    } else {
        r#"<a href="/owner/import">Import CSV</a>"#
    };
    let page = query.page;
    let controls = filters::controls(query, csrf);
    let view_toggle = if results.items.is_empty() {
        ""
    } else {
        r#"<label class="shelf-toggle"><input type="checkbox" id="shelf-view" autocomplete="off"> Shelf view</label>"#
    };
    let paged = page > 1 || results.has_more;
    let skip_pages = if paged {
        r##"<a class="cellar-skip" href="#pages">Skip to page controls</a>"##
    } else {
        ""
    };
    let can_add = results.items.iter().any(|item| !item.release_archived);
    let entry_script = if can_add {
        r#"<script type="module" src="/owner/new.js"></script>
<script type="module" src="/owner/release.js"></script>
<script type="module" src="/owner/barcode.js"></script>"#
    } else {
        ""
    };
    let can_edit = results.items.iter().any(|item| !item.bottle.archived);
    let edit_scripts = if can_edit {
        r#"<script type="module" src="/owner/contents.js"></script>
<script type="module" src="/owner/acquisition.js"></script>
<script type="module" src="/owner/metadata.js"></script>
<script type="module" src="/owner/tasting.js"></script>"#
    } else {
        ""
    };
    let bottle_scripts = if results.items.is_empty() {
        ""
    } else {
        r#"<script type="module" src="/owner/photo.js"></script>
<script type="module" src="/owner/archive.js"></script>
<script type="module" src="/owner/retirement.js"></script>
<script type="module" src="/owner/tasting-history.js"></script>"#
    };
    let named_wish = entry::draft::<16>()?;
    let draft_links_mode = super::draft_links_mode(desktop);
    let christmas_strip = super::CHRISTMAS_STRIP;
    let mut html = format!(
        r##"<!doctype html>
<html lang="en"{draft_links_mode}><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Collection · Page {page} · Caskhead</title>
<script src="/owner/history.js"></script>
<script type="module" src="/owner/wishlist.js"></script>
<script defer src="/owner/filters.js"></script>
<script defer src="/owner/bottle-id.js"></script>{entry_script}{bottle_scripts}{edit_scripts}
<script type="module" src="/owner/wish.js"></script>
<script type="module" src="/owner/convert.js"></script>
<script defer src="/owner/draft-links.js"></script>
<script defer src="/owner/christmas.js"></script>
<link rel="stylesheet" href="/owner/collection.css">
<link rel="stylesheet" href="/owner/christmas.css"></head>
<body>{christmas_strip}<main><header class="cellar-header"><strong>Caskhead</strong>
<nav class="cellar-nav" aria-label="Collection shortcuts">
<a class="cellar-skip" href="#results">Skip to results</a>{skip_pages}
<a href="/owner/dashboard">Dashboard</a>
<button type="button" id="show-wishlist" hidden>View wishlist</button>
<details class="cellar-links">
<summary>Cellar menu</summary>
<div class="cellar-links-list">
<div><h2>Collector tools</h2>
<a href="/owner/flights">Blind flights</a>
<a href="/owner/infinity">Infinity bottles</a>
<a href="/owner/sets">Collectible sets</a></div>
<div><h2>Cellar management</h2>
{import_link}
<button type="button" hidden data-wish="" data-draft="{named_wish}">Add wish by name</button>
<a href="/owner">{owner_label}</a></div>
</div></details></nav></header>
<div class="cellar-title"><h1>Collection</h1><a class="cellar-add" href="/owner/new">Add bottle</a></div>
<div class="cellar-tools">
{controls}
</div><div class="cellar-meta">
<details class="cellar-output">
<summary>Print and export</summary>
<div class="cellar-output-panel">
<div><h2>Printable catalog</h2><p>All matches for the applied filters, without purchase details or private notes.</p>
<a href="/owner/print/{filter_version}">Print catalog</a></div>
<fieldset id="csv" data-filter-version="{filter_version}"><legend>Export CSV</legend>
<p id="csv-scope">Includes all matching bottles across pages, with private costs, locations and release notes. Not a backup.</p>
<label class="archive"><input type="checkbox" id="csv-raw" autocomplete="off"> Raw text for machine import only. Never open raw CSV in a spreadsheet: formulas could run.</label>
<button type="button" aria-describedby="csv-scope" id="csv-download">Download CSV</button>
<p id="csv-result" aria-live="polite" tabindex="-1"></p></fieldset>
</div></details>
<div class="cellar-results"><p id="results" tabindex="-1">Results · Page {page}</p>{view_toggle}</div></div>
<p id="filter-reload" role="status" hidden>Filters changed while the photo dialog was open. <a href="/owner/collection">Reload the collection</a> to see current results.</p>"##
    );
    if results.items.is_empty() {
        html.push_str(
            r#"<section class="cellar-empty"><p role="status">No bottles on this page.</p>"#,
        );
        html.push_str(empty_guidance(query, native_files_unavailable));
        html.push_str("</section>");
    } else {
        html.push_str(r#"<ul class="cellar-grid" role="list">"#);
        let ids = BottleIds::new(results.items.iter().map(|item| item.bottle.id.0));
        for (index, item) in results.items.into_iter().enumerate() {
            let archived = if item.bottle.archived {
                "Archived · "
            } else {
                ""
            };
            let contents = item.bottle.contents;
            let remaining = contents.remaining_ml();
            let capacity = contents.capacity_ml();
            let fill = remaining_percent(remaining, capacity);
            let status = match contents.status() {
                BottleStatus::Sealed => "Sealed",
                BottleStatus::Opened => "Opened",
                BottleStatus::Finished => "Finished",
            };
            let bottle = u128::from_be_bytes(item.bottle.id.0);
            let release = format!("{:032x}", u128::from_be_bytes(item.bottle.release_id.0));
            // Editors read h2 and p nodes in order, including the full ID inside
            // the disclosure. Action names reference only its compact summary.
            let id_ref = ids.disclosure(item.bottle.id.0, Some(index));
            let context =
                format!("release-{index} volume-{index} bottle-ref-{index} location-{index}");
            html.push_str(&format!(
                r#"<li class="bottle-card"><div id="release-{index}"><h2>{}</h2><p>{}</p><p class="bottle-id">Release ID: {release}</p></div><div id="details-{index}"><p id="volume-{index}">{archived}{status} · {remaining} of {capacity} mL remaining ({fill})</p>{id_ref}<p id="location-{index}">Location: {}</p></div>"#,
                text(&item.name), text(item.brand.as_deref().unwrap_or("Unknown brand")),
                text(item.bottle.acquisition.location.as_deref().unwrap_or("Unknown")),
            ));
            html.push_str(r#"<div class="shelf-media">"#);
            if item.has_photo {
                html.push_str(r#"<canvas class="shelf-photo" role="img" aria-label="Saved bottle photo" hidden></canvas><span class="shelf-fallback">Photo preview unavailable</span>"#);
            } else {
                html.push_str(r#"<span class="shelf-fallback">No photo saved</span>"#);
            }
            html.push_str("</div>");
            html.push_str(r#"<div class="bottle-actions">"#);
            if !item.bottle.archived {
                html.push_str(&format!(
                    r#"<button type="button" id="tasting-{index}" aria-labelledby="tasting-{index} {context}" data-tasting="{bottle:032x}" data-revision="{}" data-draft="{}">Add tasting</button>"#,
                    item.bottle.revision,
                    entry::draft::<16>()?,
                ));
            }
            html.push_str(&format!(
                r#"<button type="button" id="tasting-history-{index}" aria-labelledby="tasting-history-{index} {context}" data-tasting-history="{bottle:032x}" data-revision="{}">Tasting history</button></div>"#,
                item.bottle.revision
            ));
            html.push_str(&format!(
                r#"<details class="bottle-more"><summary id="more-{index}" aria-labelledby="more-{index} {context}">More actions</summary><div class="bottle-specialist"><div class="bottle-action-group"><h3>Shared release</h3>"#,
            ));
            let (action, label) = if item.release_archived {
                ("restore", "Restore shared release")
            } else {
                html.push_str(&format!(
                    r#"<button type="button" id="another-{index}" aria-labelledby="another-{index} release-{index}" data-release="{release}" data-revision="{revision}">Add another of this release</button><button type="button" id="shared-{index}" aria-labelledby="shared-{index} {context}" data-shared="{release}" data-revision="{revision}">Edit shared release</button>"#,
                    revision = item.release_revision
                ));
                html.push_str(&format!(
                    r#"<button type="button" id="barcode-{index}" aria-labelledby="barcode-{index} release-{index}" data-barcode="{release}" data-revision="{}">Save barcode</button>"#,
                    item.release_revision,
                ));
                html.push_str(&format!(
                    r#"<button type="button" hidden id="wish-{index}" aria-labelledby="wish-{index} release-{index}" data-wish="{release}" data-revision="{}" data-draft="{}">Add wish for this release</button>"#,
                    item.release_revision,
                    entry::draft::<16>()?,
                ));
                ("retire", "Retire shared release")
            };
            html.push_str(&format!(
                r#"<button type="button" id="retirement-{index}" aria-labelledby="retirement-{index} {context}" data-retirement="{release}" data-revision="{}" data-action="{action}">{label}</button>"#,
                item.release_revision
            ));
            html.push_str(r#"</div><div class="bottle-action-group"><h3>This bottle</h3>"#);
            if !item.bottle.archived {
                html.push_str(&format!(
                    r#"<button type="button" id="contents-{index}" aria-labelledby="contents-{index} {context}" data-contents="{bottle:032x}" data-revision="{}" data-status="{}" data-capacity="{}" data-remaining="{}">Edit contents</button>"#,
                    item.bottle.revision, status.to_ascii_lowercase(), contents.capacity_ml(), contents.remaining_ml()
                ));
                html.push_str(&format!(
                    r#"<button type="button" id="purchase-{index}" aria-labelledby="purchase-{index} {context}" data-purchase="{bottle:032x}" data-revision="{}">Edit purchase</button>"#,
                    item.bottle.revision
                ));
                html.push_str(&format!(
                    r#"<button type="button" id="metadata-{index}" aria-labelledby="metadata-{index} {context}" data-metadata="{bottle:032x}" data-revision="{}">Edit tags and fields</button>"#,
                    item.bottle.revision
                ));
            }
            html.push_str(&format!(
                r#"<button type="button" id="photo-{index}" aria-labelledby="photo-{index} {context}" aria-haspopup="dialog" data-bottle="{bottle:032x}" data-revision="{}" data-archived="{}">Bottle photo</button>"#,
                item.bottle.revision, item.bottle.archived
            ));
            let (action, label) = if item.bottle.archived {
                ("restore", "Restore bottle")
            } else {
                ("archive", "Archive bottle")
            };
            html.push_str(&format!(
                r#"<button type="button" id="archive-{index}" aria-labelledby="archive-{index} {context}" data-archive="{bottle:032x}" data-revision="{}" data-action="{action}">{label}</button></div></div></details></li>"#,
                item.bottle.revision
            ));
        }
        html.push_str("</ul>");
        html.push_str(include_str!("photo.html"));
        html.push_str(include_str!("archive.html"));
        html.push_str(include_str!("retirement.html"));
        html.push_str(include_str!("tasting-history.html"));
        if can_edit {
            html.push_str(include_str!("contents.html"));
            html.push_str(&super::acquisition::form());
            html.push_str(include_str!("metadata.html"));
            html.push_str(include_str!("tasting.html"));
        }
        if can_add {
            html.push_str(include_str!("release.html"));
            html.push_str(include_str!("barcode.html"));
            html.push_str(&entry::render_form(
                include_str!("another.html"),
                csrf,
                draft,
            ));
        }
    }
    html.push_str(&wish::form());
    html.push_str(&convert::form()?);
    if paged {
        html.push_str(r#"<nav id="pages" tabindex="-1" aria-label="Collection pages">"#);
        if page > 1 {
            html.push_str(&format!(
                "<a rel=\"prev\" href=\"/owner/collection/{}\">Previous page</a>",
                page - 1
            ));
        }
        if results.has_more
            && let Some(next) = page.checked_add(1)
        {
            html.push_str(&format!(
                "<a rel=\"next\" href=\"/owner/collection/{next}\">Next page</a>"
            ));
        }
        html.push_str("</nav>");
    }
    html.push_str(include_str!("wishlist.html"));
    // Opening an editor replaces main's children, not the shared dialog template.
    html.push_str("</main>");
    html.push_str(super::DRAFT_LINKS_TEMPLATE);
    html.push_str("</body></html>");
    Ok(entry::editor_links(html, desktop))
}

// Mirror the contents editor. Reserve 0% and 100% for exact endpoints.
fn remaining_percent(amount: u32, capacity: u32) -> String {
    let capacity = u64::from(capacity);
    let scaled = u64::from(amount) * 100;
    if scaled > 0 && scaled < capacity {
        "under 1%".into()
    } else if scaled < 100 * capacity && scaled > 99 * capacity {
        "over 99%".into()
    } else {
        format!("{}%", (scaled + capacity / 2) / capacity)
    }
}

fn empty_guidance(query: &CollectionQuery, native_files_unavailable: bool) -> &'static str {
    if query.page > 1 {
        r#"<p>Return to the first page to see the current results. <a href="/owner/collection">First page</a></p>"#
    } else if query.bottle_id.is_some() {
        "<p>No bottles match these filters. Check the Bottle ID, clear other filters and include archived bottles. A pending save may still finish. Do not resubmit.</p>"
    } else if !query.search.is_empty()
        || query.status.is_some()
        || query.kind.is_some()
        || query.location.is_some()
        || query.tag.is_some()
    {
        "<p>No bottles match these filters. Broaden your search or choose Clear filters above.</p>"
    } else {
        match (native_files_unavailable, query.include_archived) {
            (true, true) => {
                r#"<p>Your shelf is empty. <a href="/owner/new">Add a sealed bottle</a> to get started.</p>"#
            }
            (true, false) => {
                r#"<p>Your active shelf is empty. <a href="/owner/new">Add a sealed bottle</a> to stock it. To see archived bottles, use Advanced filters.</p>"#
            }
            (false, true) => {
                r#"<p>Your shelf is empty. <a href="/owner/new">Add a sealed bottle</a> or <a href="/owner/import">import a CSV</a> to get started.</p>"#
            }
            (false, false) => {
                r#"<p>Your active shelf is empty. <a href="/owner/new">Add a sealed bottle</a> or <a href="/owner/import">import a CSV</a> to stock it. To see archived bottles, use Advanced filters.</p>"#
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{Acquisition, Bottle, BottleContents, BottleId, CollectionItem, ReleaseId},
        web::owner::{COOKIE, Session},
    };
    use std::{
        future::poll_fn,
        sync::{Arc, Mutex},
        task::Poll,
    };

    #[test]
    fn remaining_percent_distinguishes_near_empty_and_near_full_from_endpoints() {
        for (amount, capacity, expected) in [
            (0, 750, "0%"),
            (1, 750, "under 1%"),
            (188, 750, "25%"),
            (147, 200, "74%"),
            (749, 750, "over 99%"),
            (750, 750, "100%"),
            (u32::MAX - 1, u32::MAX, "over 99%"),
        ] {
            assert_eq!(remaining_percent(amount, capacity), expected);
        }
    }

    #[test]
    fn empty_cellar_guides_first_use_filter_recovery_and_missing_pages() {
        for (query, guidance, link) in [
            (
                CollectionQuery::default(),
                "Your active shelf is empty.",
                "href=\"/owner/new\">Add a sealed bottle</a>",
            ),
            (
                CollectionQuery {
                    search: "Rye".into(),
                    ..Default::default()
                },
                "No bottles match these filters.",
                "Clear filters",
            ),
            (
                CollectionQuery {
                    bottle_id: Some(BottleId([1; 16])),
                    ..Default::default()
                },
                "Check the Bottle ID",
                "A pending save may still finish. Do not resubmit.",
            ),
            (
                CollectionQuery {
                    page: 9,
                    ..Default::default()
                },
                "Return to the first page to see the current results.",
                "href=\"/owner/collection\">First page</a>",
            ),
        ] {
            let html = render(
                &query,
                0,
                "test-csrf",
                CollectionPage {
                    items: vec![],
                    has_more: false,
                },
                "test-draft",
                false,
                false,
            )
            .unwrap();
            assert!(html.contains(r#"<a href="/owner">Owner session</a>"#));
            let empty = html
                .split_once(r#"<section class="cellar-empty""#)
                .unwrap()
                .1
                .split_once("</section>")
                .unwrap()
                .0;
            assert!(empty.contains(guidance), "{empty}");
            assert!(empty.contains(link), "{empty}");
            assert!(!html.contains("class=\"cellar-grid\""));
            assert!(!html.contains("id=\"shelf-view\""));
        }
    }

    #[test]
    fn empty_shelf_offers_csv_import_only_when_file_selection_is_available() {
        let import = r#"href="/owner/import""#;
        for (desktop, native_files_unavailable) in [(true, true), (true, false), (false, false)] {
            for include_archived in [false, true] {
                let html = render(
                    &CollectionQuery {
                        include_archived,
                        ..Default::default()
                    },
                    0,
                    "test-csrf",
                    CollectionPage {
                        items: vec![],
                        has_more: false,
                    },
                    "test-draft",
                    desktop,
                    native_files_unavailable,
                )
                .unwrap();
                assert!(html.contains(r#"<a class="cellar-add" href="/owner/new">Add bottle</a>"#));
                let menu = html
                    .split_once("<summary>Cellar menu</summary>")
                    .unwrap()
                    .1
                    .split_once("</details>")
                    .unwrap()
                    .0;
                let empty = html
                    .split_once(r#"<section class="cellar-empty""#)
                    .unwrap()
                    .1
                    .split_once("</section>")
                    .unwrap()
                    .0;
                assert!(empty.contains(if include_archived {
                    "Your shelf is empty."
                } else {
                    "Your active shelf is empty."
                }));
                assert!(empty.contains(r#"href="/owner/new">Add a sealed bottle</a>"#));
                assert_eq!(empty.contains("use Advanced filters"), !include_archived);
                assert_eq!(menu.contains(import), !native_files_unavailable, "{menu}");
                assert_eq!(empty.contains("import a CSV"), !native_files_unavailable);
                assert_eq!(empty.contains(import), !native_files_unavailable);
            }
        }
    }

    #[test]
    fn cellar_cards_keep_exact_duplicate_identity_and_put_specialist_actions_behind_disclosure() {
        let ids = [0xc9_u128, 0xca, 0x10000c9];
        let items = ids
            .into_iter()
            .enumerate()
            .map(|(index, id)| CollectionItem {
                bottle: Bottle {
                    id: BottleId(id.to_be_bytes()),
                    release_id: ReleaseId([if index == 2 { 4 } else { 3 }; 16]),
                    contents: BottleContents::new(750, 350, BottleStatus::Opened).unwrap(),
                    acquisition: Acquisition {
                        location: Some("Rack  <A>\nUpper & lower".into()),
                        ..Default::default()
                    },
                    revision: 9_007_199_254_740_993,
                    archived: index == 2,
                },
                release_revision: 7,
                release_archived: index == 2,
                has_photo: index == 1,
                name: "Rye  <Reserve>\nSecond line".into(),
                brand: Some("A & B".into()),
                kind: None,
                abv_bp: None,
            })
            .collect();
        let html = render(
            &CollectionQuery {
                include_archived: true,
                ..Default::default()
            },
            42,
            "test-csrf",
            CollectionPage {
                items,
                has_more: false,
            },
            "test-draft",
            false,
            false,
        )
        .unwrap();
        assert!(html.contains(r#"<input type="checkbox" id="shelf-view" autocomplete="off">"#));
        let (_, grid) = html
            .split_once(r#"<ul class="cellar-grid" role="list">"#)
            .unwrap();
        let grid = grid.split_once("</ul>").unwrap().0;
        let cards: Vec<_> = grid.split(r#"<li class="bottle-card">"#).skip(1).collect();
        assert_eq!(cards.len(), 3);
        for (index, card) in cards.into_iter().enumerate() {
            let bottle = format!("{:032x}", ids[index]);
            let short = ["…00000c9", "…0000ca", "…10000c9"][index];
            let release = if index == 2 { "04" } else { "03" }.repeat(16);
            let (primary, more) = card.split_once(r#"<details class="bottle-more">"#).unwrap();
            assert!(primary.contains("<h2>Rye  &lt;Reserve&gt;\nSecond line</h2><p>A &amp; B</p>"));
            assert_eq!(primary.contains(r#"class="shelf-photo""#), index == 1);
            assert!(primary.contains(if index == 1 {
                "Photo preview unavailable"
            } else {
                "No photo saved"
            }));
            assert!(primary.contains("Opened · 350 of 750 mL remaining"));
            assert!(primary.contains(&format!(
                "<p id=\"location-{index}\">Location: Rack  &lt;A&gt;\nUpper &amp; lower</p>"
            )));
            assert!(primary.contains(&format!(
                r#"<p class="bottle-id">Release ID: {release}</p>"#
            )));
            let id_ref = primary
                .split_once(r#"<details class="bottle-id-reference">"#)
                .unwrap()
                .1
                .split_once("</details>")
                .unwrap()
                .0;
            assert!(id_ref.starts_with(&format!(
                r#"<summary id="bottle-ref-{index}">Bottle ID: {short}</summary>"#
            )));
            assert!(id_ref.contains(&format!(r#"<p class="bottle-id">Bottle ID: {bottle}</p>"#)));
            assert!(id_ref.contains(&format!(r#"data-copy-bottle-id="{bottle}""#)));
            assert!(primary.contains(r#"<div class="bottle-actions">"#));
            assert!(primary.contains(&format!(
                r#"aria-labelledby="tasting-history-{index} release-{index} volume-{index} bottle-ref-{index} location-{index}" data-tasting-history="{bottle}" data-revision="9007199254740993""#
            )));
            assert_eq!(primary.contains("Add tasting</button>"), index < 2);
            assert_eq!(primary.contains("Archived · Opened"), index == 2);
            assert!(more.starts_with(&format!(
                r#"<summary id="more-{index}" aria-labelledby="more-{index} release-{index} volume-{index} bottle-ref-{index} location-{index}">More actions</summary>"#
            )));
            assert!(more.contains(&format!(
                r#"aria-labelledby="photo-{index} release-{index} volume-{index} bottle-ref-{index} location-{index}" aria-haspopup="dialog" data-bottle="{bottle}" data-revision="9007199254740993""#
            )));
            assert_eq!(
                more.contains(&format!(r#"data-release="{release}" data-revision="7""#)),
                index < 2
            );
            assert_eq!(more.contains("Restore shared release</button>"), index == 2);
            let action = if index < 2 { "archive" } else { "restore" };
            assert!(more.contains(&format!(
                r#"data-archive="{bottle}" data-revision="9007199254740993" data-action="{action}""#
            )));
        }
    }

    #[tokio::test]
    async fn collection_read_error_rechecks_filters_and_session() {
        // No schema: the read will fail once the only connection is released.
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        for (change_filters, logout, expected) in [
            (false, false, StatusCode::INTERNAL_SERVER_ERROR),
            (true, false, StatusCode::CONFLICT),
            (true, true, StatusCode::UNAUTHORIZED),
        ] {
            let now = Instant::now();
            let state = Arc::new(Mutex::new(Access::Active(Session {
                session: "test-owner".into(),
                csrf: "test-csrf".into(),
                start: now,
                last: now,
                filters: Default::default(),
                filter_version: 0,
                preview: None,
            })));
            let mut headers = HeaderMap::new();
            headers.insert(
                header::COOKIE,
                format!("{COOKIE}=test-owner").parse().unwrap(),
            );
            let connection = pool.acquire().await.unwrap();
            let mut read = Box::pin(page(
                State(state.clone()),
                Extension(pool.clone()),
                headers,
                Uri::from_static("/owner/collection"),
            ));
            // With the connection held, the first poll stops after capturing filters.
            poll_fn(|cx| {
                assert!(read.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
            {
                let mut access = state.lock().unwrap();
                if change_filters {
                    let Access::Active(owner) = &mut *access else {
                        panic!("expected an active session");
                    };
                    owner.filters.search = "Changed".into();
                    owner.filter_version += 1;
                }
                if logout {
                    *access = Access::Closed;
                }
            }
            drop(connection);
            let response = read.await.unwrap_or_else(IntoResponse::into_response);
            assert_eq!(response.status(), expected);
        }
    }
}
