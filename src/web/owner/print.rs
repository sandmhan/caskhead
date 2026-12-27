//! Read-only, release-only catalog for the checked version of the owner's filters.

use super::{Access, Reply, Shared, authenticate, print_layout};
use crate::storage::print_selection;
use axum::{
    Extension,
    extract::State,
    http::{HeaderMap, StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
};
use sqlx::SqlitePool;
use std::time::Instant;

const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

pub(super) async fn style() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        if crate::web::candidate() {
            concat!(include_str!("print.css"), include_str!("../palette.css"))
        } else {
            include_str!("print.css")
        },
    )
}

pub(super) async fn page(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    uri: Uri,
) -> Reply {
    let (query, version, desktop) = {
        let mut access = state.lock().map_err(|_| INTERNAL)?;
        let desktop = matches!(*access, Access::Desktop { .. });
        let owner = authenticate(&mut access, &headers, Instant::now())?;
        let Some(version) = uri
            .path()
            .strip_prefix("/owner/print/")
            .and_then(|raw| raw.parse::<u64>().ok().filter(|n| n.to_string() == raw))
        else {
            return Ok(problem(
                StatusCode::BAD_REQUEST,
                "Invalid print link",
                "Open the print view from the collection.",
            ));
        };
        if owner.filter_version != version {
            return Ok(stale());
        }
        (owner.filters.clone(), version, desktop)
    };

    let labels = match pool.acquire().await {
        Ok(mut db) => print_selection::select(&mut db, &query).await,
        Err(error) => Err(error),
    };
    let response = match labels {
        Ok(Some(labels)) => Html(print_layout::render(&labels, desktop)).into_response(),
        Ok(None) => problem(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Too many matching bottles",
            "Narrow the filters to 10,000 matching bottles or fewer, then open the print view again.",
        ),
        Err(_) => problem(
            INTERNAL,
            "Printable catalog unavailable",
            "The catalog could not be read. Try again from the collection.",
        ),
    };

    // Recheck after reading and rendering, including on errors. Never hold
    // the session lock or keep a pool connection during rendering or delivery.
    let mut access = state.lock().map_err(|_| INTERNAL)?;
    let now = Instant::now();
    let owner = authenticate(&mut access, &headers, now)?;
    if owner.filter_version != version {
        return Ok(stale());
    }
    owner.last = now;
    Ok(response)
}

fn stale() -> Response {
    problem(
        StatusCode::CONFLICT,
        "Collection filters changed",
        "Check the current filters, then open the print view again.",
    )
}

fn problem(status: StatusCode, title: &'static str, message: &'static str) -> Response {
    let html = format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Caskhead</title>
<link rel="stylesheet" href="/owner/print.css"></head>
<body><main><h1>{title}</h1><p>{message}</p>
<p><a href="/owner/collection">Back to collection</a></p>
</main></body></html>"#,
    );
    (status, Html(html)).into_response()
}
