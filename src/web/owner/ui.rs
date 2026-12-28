//! Candidate-only owner documents and a bounded projection of the same legacy snapshot.
use super::{Access, Reply, Shared, authenticate, collection, registry};
use crate::domain::{BottleStatus, CollectionPage, CollectionQuery, CollectionSort};
use axum::{
    Extension, Router,
    extract::State,
    http::{HeaderMap, StatusCode, Uri, header},
    response::IntoResponse,
    routing::{get, post},
};
use serde_json::json;
use std::time::Instant;

pub(super) fn routes() -> Router<Shared> {
    Router::new()
        .route("/owner/collection", get(shell))
        .route("/owner/collection/{page}", get(shell))
        .route("/owner/ui/legacy/{page}", get(collection::page))
        .route("/owner/ui/actions/{version}/{page}", get(collection::page))
        .route("/owner/ui/collection/{page}", get(collection::page))
        .route("/owner/ui/overview", get(super::dashboard::overview))
        .route("/owner/ui/tools", get(super::destinations::page))
        .route("/owner/ui/transfers", get(super::destinations::page))
        .route("/owner/ui/assets/appearance.js", get(asset))
        .route("/owner/ui/drafts", get(drafts))
        .route("/owner/ui/bottle", get(bottle))
        .route(
            registry::PATH,
            post(registry::lookup).layer(Extension(registry::Service::configured())),
        )
        .route("/owner/ui/assets/owner.js", get(asset))
        .route("/owner/ui/assets/owner.css", get(asset))
}

// Issue fresh identities only when opening an editor, never on a list read.
async fn drafts(
    State(state): State<Shared>,
    #[cfg(feature = "ocr")] engine: Option<axum::Extension<crate::media::ocr::Tesseract>>,
    headers: HeaderMap,
) -> Reply {
    super::authorize_read(&state, &headers)?;
    let access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let desktop = matches!(*access, Access::Desktop { .. });
    let files = !desktop || !cfg!(target_os = "macos");
    #[cfg(feature = "ocr")]
    let ocr = desktop && files && engine.is_some();
    #[cfg(not(feature = "ocr"))]
    let ocr = false;
    json_reply(
        json!({"new":super::entry::draft::<32>()?,"reuse":super::entry::draft::<16>()?,
        "desktop":desktop,"files":files,"ocr":ocr}),
    )
}

fn json_reply(value: serde_json::Value) -> Reply {
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        value.to_string(),
    )
        .into_response())
}

// Reconcile outside the applied scope without changing session filters.
async fn bottle(
    State(state): State<Shared>,
    axum::Extension(pool): axum::Extension<sqlx::SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    let id = super::target(&state, &headers)?;
    let query = CollectionQuery {
        bottle_id: Some(id),
        include_archived: true,
        ..Default::default()
    };
    let result = crate::application::collection(&pool, &query).await;
    super::authorize_read(&state, &headers)?;
    super::recheck(&state, &headers)?;
    let item = result
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .items
        .into_iter()
        .find(|item| item.bottle.id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    json_reply(summary(item))
}

async fn asset(State(state): State<Shared>, headers: HeaderMap, uri: Uri) -> Reply {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    authenticate(&mut access, &headers, Instant::now())?;
    let (mime, body) = match uri.path() {
        "/owner/ui/assets/appearance.js" => (
            "text/javascript; charset=utf-8",
            include_str!("appearance.js"),
        ),
        "/owner/ui/assets/owner.js" => (
            "text/javascript; charset=utf-8",
            include_str!(concat!(env!("OUT_DIR"), "/owner.js")),
        ),
        "/owner/ui/assets/owner.css" => (
            "text/css; charset=utf-8",
            include_str!(concat!(env!("OUT_DIR"), "/owner.css")),
        ),
        _ => return Err(StatusCode::NOT_FOUND),
    };
    Ok(([(header::CONTENT_TYPE, mime)], body).into_response())
}

async fn shell(State(state): State<Shared>, headers: HeaderMap, uri: Uri) -> Reply {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let desktop = matches!(*access, Access::Desktop { .. });
    let csrf = &authenticate(&mut access, &headers, Instant::now())?.csrf;
    let Some(page) = collection::number(&uri) else {
        return Ok(collection::problem(
            StatusCode::BAD_REQUEST,
            "Invalid page number",
            desktop,
        ));
    };
    #[cfg(feature = "ocr")]
    let label = if desktop && !cfg!(target_os = "macos") {
        include_str!("label.html")
    } else {
        ""
    };
    #[cfg(not(feature = "ocr"))]
    let label = "";
    let account = if desktop {
        "Window settings"
    } else {
        "Owner settings"
    };
    let mode = super::draft_links_mode(desktop);
    let strip = super::CHRISTMAS_STRIP;
    let html = format!(
        r##"<!doctype html><html lang="en"{mode}><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Collection · Caskhead</title><script src="/owner/history.js"></script>
<link rel="stylesheet" href="/owner/ui/assets/owner.css">
<script src="/owner/ui/assets/appearance.js"></script>
<link rel="stylesheet" href="/owner/christmas.css"><script defer src="/owner/christmas.js"></script>
<script type="module" src="/owner/ui/assets/owner.js"></script></head>
<body><header><strong>Caskhead</strong><nav aria-label="Cellar navigation"><a class="skip" href="#content">Skip to content</a><a aria-current="page" href="/owner/collection">Collection</a><a href="/owner/ui/overview">Overview</a><a href="/owner/ui/tools">Collector tools</a><a href="/owner/ui/transfers">Transfers</a><a href="/owner">{account}</a></nav>{strip}</header>
<main id="content" tabindex="-1"><div class="bar"><h1>Collection</h1><a class="primary" href="/owner/new">Add bottle</a></div>
<input type="hidden" name="csrf" value="{csrf}">
<section data-page="{page}"><p>Loading page {page}… If it doesn’t load, open the original collection below.</p></section>
<template id="label-template">{label}</template>
<footer><a href="/owner/ui/legacy/{page}">Open original collection</a> · <a href="/owner/new">Original entry form</a></footer></main></body></html>"##
    );
    Ok(super::collection_html(html, desktop, uri.path()).into_response())
}

fn status(value: BottleStatus) -> &'static str {
    match value {
        BottleStatus::Opened => "opened",
        BottleStatus::Finished => "finished",
        BottleStatus::Sealed => "sealed",
    }
}

pub(super) fn project(query: &CollectionQuery, version: u64, results: CollectionPage) -> Reply {
    let id = |bytes| format!("{:032x}", u128::from_be_bytes(bytes));
    let sort = match query.sort {
        CollectionSort::Name => "name",
        CollectionSort::PurchaseNewest => "newest",
        CollectionSort::RemainingLeast => "remaining",
    };
    let items: Vec<_> = results.items.into_iter().map(summary).collect();
    let page = json!({
        "page":query.page, "has_more":results.has_more, "filter_version":version.to_string(),
        "applied": {"search":query.search, "kind":query.kind, "location":query.location,
            "tag":query.tag, "bottle_id":query.bottle_id.map(|v| id(v.0)),
            "status":query.status.map(status), "archived":query.include_archived, "sort":sort},
        "items":items
    });
    json_reply(page)
}

fn summary(item: crate::domain::CollectionItem) -> serde_json::Value {
    let id = |bytes| format!("{:032x}", u128::from_be_bytes(bytes));
    let bottle = item.bottle;
    json!({
        "bottle": id(bottle.id.0), "release": id(bottle.release_id.0),
        "revision": bottle.revision.to_string(), "release_revision": item.release_revision.to_string(),
        "archived": bottle.archived, "retired": item.release_archived, "has_photo": item.has_photo,
        "name": item.name, "brand": item.brand, "kind": item.kind, "abv_bp": item.abv_bp,
        "location": bottle.acquisition.location, "status": status(bottle.contents.status()),
        "capacity_ml": bottle.contents.capacity_ml(), "remaining_ml": bottle.contents.remaining_ml()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::owner::{COOKIE, IDLE, Session};
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    };

    #[tokio::test]
    async fn assets_respect_idle_and_revocation_even_with_a_valid_cookie() {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, format!("{COOKIE}=sample").parse().unwrap());
        let script = Uri::from_static("/owner/ui/assets/owner.js");
        let last = Instant::now() - IDLE;
        let state = Arc::new(Mutex::new(Access::Active(
            Session::new("sample".into(), last).unwrap(),
        )));
        assert_eq!(
            asset(State(state.clone()), headers.clone(), script.clone())
                .await
                .unwrap_err(),
            StatusCode::UNAUTHORIZED
        );
        let revoked = Arc::new(AtomicBool::new(false));
        *state.lock().unwrap() = Access::Desktop {
            owner: Session::new("sample".into(), last).unwrap(),
            revoked: revoked.clone(),
        };
        asset(State(state.clone()), headers.clone(), script.clone())
            .await
            .unwrap();
        let page = Uri::from_static("/owner/collection");
        shell(State(state.clone()), headers.clone(), page.clone())
            .await
            .unwrap();
        assert!(matches!(&*state.lock().unwrap(), Access::Desktop{owner,..} if owner.last==last));
        revoked.store(true, Ordering::Release);
        assert_eq!(
            asset(State(state.clone()), headers.clone(), script)
                .await
                .unwrap_err(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            shell(State(state), headers, page).await.unwrap_err(),
            StatusCode::UNAUTHORIZED
        );
    }
}
