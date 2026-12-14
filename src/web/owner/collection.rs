//! Bounded, read-only collection pages. Only page numbers go into URLs.
use super::{Reply, Shared, authenticate, filters};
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
    let mut query = {
        let mut access = state
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        authenticate(&mut access, &headers, Instant::now())?
            .filters
            .clone()
    };
    let page = match uri.path().strip_prefix("/owner/collection/") {
        None => 1,
        Some(s) => s
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0 && n.to_string() == s)
            .ok_or(StatusCode::BAD_REQUEST)?,
    };
    query.page = page;
    let result = application::collection(&pool, &query).await;
    // Don't hold the session lock during I/O. Sign-out or expiry wins the race.
    let csrf = {
        let mut access = state
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let now = Instant::now();
        let owner = authenticate(&mut access, &headers, now)?;
        owner.last = now;
        owner.csrf.clone()
    };
    match result {
        Ok(items) => Ok(Html(render(&query, &csrf, items)).into_response()),
        Err(_) => Ok((StatusCode::INTERNAL_SERVER_ERROR, Html("<!doctype html><html lang=\"en\"><title>Collection unavailable</title><main><h1>Collection unavailable</h1><p>Try reloading the page or return to your <a href=\"/owner\">owner session</a>.</p></main></html>" )).into_response()),
    }
}

// Database strings go exclusively in text nodes, never in markup or URLs.
pub(super) fn text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn render(query: &CollectionQuery, csrf: &str, results: CollectionPage) -> String {
    let page = query.page;
    let controls = filters::controls(query, csrf);
    let mut html = format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Collection · Page {page} · Caskhead</title>
<script src="/owner/history.js"></script>
<script defer src="/owner/filters.js"></script>
<link rel="stylesheet" href="/owner/collection.css"></head>
<body><header><strong>Caskhead</strong><a href="/owner">Owner session</a></header>
<main><h1>Collection</h1>{controls}<p>Page {page}</p>"#
    );
    if results.items.is_empty() {
        html.push_str("<p role=\"status\">No bottles on this page.</p>");
        if page > 1 {
            html.push_str("<a href=\"/owner/collection\">First page</a>");
        }
    } else {
        html.push_str("<ul>");
        for item in results.items {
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
            html.push_str(&format!(
                "<li><h2>{}</h2><p>{}</p><p>{archived}{status} · {} of {} mL remaining</p><p>Location: {}</p></li>",
                text(&item.name), text(item.brand.as_deref().unwrap_or("Unknown brand")),
                contents.remaining_ml(), contents.capacity_ml(),
                text(item.bottle.acquisition.location.as_deref().unwrap_or("Unknown")),
            ));
        }
        html.push_str("</ul>");
    }
    if page > 1 || results.has_more {
        html.push_str("<nav aria-label=\"Collection pages\">");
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
    html.push_str("</main></body></html>");
    html
}
