//! Bounded, read-only collection pages. Only page numbers go into URLs.
use super::{Reply, Shared, authenticate, convert, entry, filters, wish};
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
        include_str!("collection.css"),
    )
}

pub(super) async fn page(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    uri: Uri,
) -> Reply {
    let (mut query, filter_version) = {
        let mut access = state
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let owner = authenticate(&mut access, &headers, Instant::now())?;
        (owner.filters.clone(), owner.filter_version)
    };
    let page = match uri.path().strip_prefix("/owner/collection/") {
        None => 1,
        Some(s) => match s.parse::<u32>() {
            Ok(n) if n > 0 && n.to_string() == s => n,
            _ => return Ok(problem(StatusCode::BAD_REQUEST, "Invalid page number")),
        },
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
            return Ok(problem(StatusCode::CONFLICT, "Collection filters changed"));
        }
        owner.last = now;
        owner.csrf.clone()
    };
    match result {
        Ok(items) => Ok(Html(render(
            &query,
            filter_version,
            &csrf,
            items,
            &entry::draft::<16>()?,
        )?)
        .into_response()),
        Err(_) => Ok(problem(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Collection unavailable",
        )),
    }
}

pub(super) fn timed_out() -> axum::response::Response {
    problem(StatusCode::REQUEST_TIMEOUT, "Collection timed out")
}

fn problem(status: StatusCode, title: &'static str) -> axum::response::Response {
    let html = format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Caskhead</title>
<link rel="stylesheet" href="/owner/collection.css"></head>
<body><main class="session"><h1>{title}</h1>
<p><a href="/owner/collection">Try the first page</a></p>
<p><a href="/owner">Return to your owner session</a></p>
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
) -> Result<String, StatusCode> {
    let page = query.page;
    let controls = filters::controls(query, csrf);
    let paged = page > 1 || results.has_more;
    let skip_pages = if paged {
        r##"<a href="#pages">Skip to page controls</a>"##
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
    let mut html = format!(
        r##"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Collection · Page {page} · Caskhead</title>
<script src="/owner/history.js"></script>
<script type="module" src="/owner/wishlist.js"></script>
<script defer src="/owner/filters.js"></script>{entry_script}{bottle_scripts}{edit_scripts}
<script type="module" src="/owner/wish.js"></script>
<script type="module" src="/owner/convert.js"></script>
<link rel="stylesheet" href="/owner/collection.css"></head>
<body><header><strong>Caskhead</strong><a href="/owner">Owner session</a></header>
<main><h1>Collection</h1>
<nav aria-label="Collection shortcuts"><a href="#results">Skip to results</a>{skip_pages}<a href="/owner/dashboard">View dashboard</a><a href="/owner/flights">Set up a blind flight</a><a href="/owner/infinity">Infinity bottles</a><a href="/owner/sets">Collectible sets</a><a href="/owner/new">Add a sealed bottle</a><a href="/owner/import">Import CSV</a><button type="button" hidden data-wish="" data-draft="{named_wish}">Add wish by name</button><button type="button" id="show-wishlist" hidden>View wishlist</button></nav>
{controls}
<p><a href="/owner/print/{filter_version}">Print catalog</a> (all matches for the applied filters)</p>
<fieldset id="csv" data-filter-version="{filter_version}"><legend>Export CSV</legend>
<p id="csv-scope">Includes all matching bottles across pages, with private costs, locations and release notes. Not a backup.</p>
<label class="archive"><input type="checkbox" id="csv-raw" autocomplete="off"> Raw text for machine import only. Never open raw CSV in a spreadsheet: formulas could run.</label>
<button type="button" aria-describedby="csv-scope" id="csv-download">Download CSV</button>
<p id="csv-result" aria-live="polite" tabindex="-1"></p></fieldset>
<p id="results" tabindex="-1">Results · Page {page}</p>
<p id="filter-reload" role="status" hidden>Filters changed while the photo dialog was open. <a href="/owner/collection">Reload the collection</a> to see current results.</p>"##
    );
    if results.items.is_empty() {
        html.push_str("<p role=\"status\">No bottles on this page.</p>");
        if page > 1 {
            html.push_str("<a href=\"/owner/collection\">First page</a>");
        }
    } else {
        html.push_str("<ul>");
        for (index, item) in results.items.into_iter().enumerate() {
            let archived = if item.bottle.archived {
                "Archived · "
            } else {
                ""
            };
            let contents = item.bottle.contents;
            let status = match contents.status() {
                BottleStatus::Sealed => "Sealed",
                BottleStatus::Opened => "Opened",
                BottleStatus::Finished => "Finished",
            };
            let bottle = u128::from_be_bytes(item.bottle.id.0);
            let release = format!("{:032x}", u128::from_be_bytes(item.bottle.release_id.0));
            // Card actions read the first paragraph as the brand; Location's style needs it last.
            html.push_str(&format!(
                r#"<li><div id="release-{index}"><h2>{}</h2><p>{}</p><p>Release ID: {release}</p></div><div id="details-{index}"><p>{archived}{status} · {} of {} mL remaining</p><p>Bottle ID: {bottle:032x}</p><p>Location: {}</p></div>"#,
                text(&item.name), text(item.brand.as_deref().unwrap_or("Unknown brand")),
                contents.remaining_ml(), contents.capacity_ml(),
                text(item.bottle.acquisition.location.as_deref().unwrap_or("Unknown")),
            ));
            let (action, label) = if item.release_archived {
                ("restore", "Restore shared release")
            } else {
                html.push_str(&format!(
                    r#"<button type="button" id="another-{index}" aria-labelledby="another-{index} release-{index}" data-release="{release}" data-revision="{revision}">Add another of this release</button><button type="button" id="shared-{index}" aria-labelledby="shared-{index} release-{index} details-{index}" data-shared="{release}" data-revision="{revision}">Edit shared release</button>"#,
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
                r#"<button type="button" id="retirement-{index}" aria-labelledby="retirement-{index} release-{index} details-{index}" data-retirement="{release}" data-revision="{}" data-action="{action}">{label}</button>"#,
                item.release_revision
            ));
            if !item.bottle.archived {
                html.push_str(&format!(
                    r#"<button type="button" id="contents-{index}" aria-labelledby="contents-{index} release-{index} details-{index}" data-contents="{bottle:032x}" data-revision="{}" data-status="{}" data-capacity="{}" data-remaining="{}">Edit contents</button>"#,
                    item.bottle.revision, status.to_ascii_lowercase(), contents.capacity_ml(), contents.remaining_ml()
                ));
                html.push_str(&format!(
                    r#"<button type="button" id="purchase-{index}" aria-labelledby="purchase-{index} release-{index} details-{index}" data-purchase="{bottle:032x}" data-revision="{}">Edit purchase</button>"#,
                    item.bottle.revision
                ));
                html.push_str(&format!(
                    r#"<button type="button" id="metadata-{index}" aria-labelledby="metadata-{index} release-{index} details-{index}" data-metadata="{bottle:032x}" data-revision="{}">Edit tags and fields</button>"#,
                    item.bottle.revision
                ));
                html.push_str(&format!(
                    r#"<button type="button" id="tasting-{index}" aria-labelledby="tasting-{index} release-{index} details-{index}" data-tasting="{bottle:032x}" data-revision="{}" data-draft="{}">Add tasting</button>"#,
                    item.bottle.revision,
                    entry::draft::<16>()?,
                ));
            }
            html.push_str(&format!(
                r#"<button type="button" id="photo-{index}" aria-labelledby="photo-{index} release-{index} details-{index}" aria-haspopup="dialog" data-bottle="{bottle:032x}" data-revision="{}" data-archived="{}">Bottle photo</button>"#,
                item.bottle.revision, item.bottle.archived
            ));
            html.push_str(&format!(
                r#"<button type="button" id="tasting-history-{index}" aria-labelledby="tasting-history-{index} release-{index} details-{index}" data-tasting-history="{bottle:032x}" data-revision="{}">Tasting history</button>"#,
                item.bottle.revision
            ));
            let (action, label) = if item.bottle.archived {
                ("restore", "Restore bottle")
            } else {
                ("archive", "Archive bottle")
            };
            html.push_str(&format!(
                r#"<button type="button" id="archive-{index}" aria-labelledby="archive-{index} release-{index} details-{index}" data-archive="{bottle:032x}" data-revision="{}" data-action="{action}">{label}</button></li>"#,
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
    html.push_str("</main></body></html>");
    Ok(html)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::owner::{Access, COOKIE, Session};
    use std::{
        future::poll_fn,
        sync::{Arc, Mutex},
        task::Poll,
    };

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
