//! Native, host-operated flight setup, private pouring order and anonymous display.
use super::{Reply, Shared, authenticate, collection::text, entry, flight_sheet, recheck};
use crate::{
    application::flights::{FlightError, SavedFlight, load_flight, load_flight_in},
    domain::FlightId,
    storage::flight_labels::{self, Label},
};
use axum::{
    Extension,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse},
};
use sqlx::SqlitePool;
use std::{fmt::Write as _, time::Instant};

pub(super) const PATH: &str = "/owner/flights";
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("flights.js"),
    )
}

pub(super) async fn setup(State(state): State<Shared>, headers: HeaderMap) -> Reply {
    let mut access = state.lock().map_err(|_| INTERNAL)?;
    let now = Instant::now();
    let owner = authenticate(&mut access, &headers, now)?;
    owner.last = now;
    let form = entry::render_form(
        include_str!("flights.html"),
        &owner.csrf,
        &entry::draft::<16>()?,
    );
    Ok(Html(document("Set up a blind flight", &form)).into_response())
}

fn document(title: &str, body: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Caskhead</title>
<link rel="stylesheet" href="/owner/collection.css">
<script src="/owner/history.js"></script></head>
<body><header><strong>Caskhead</strong><nav aria-label="Owner navigation">
<a href="/owner">Owner session</a><a href="/owner/collection">View collection</a>
</nav></header><main class="dashboard"><h1>{title}</h1>{body}</main></body></html>"#
    )
}

fn identify(state: &Shared, headers: &HeaderMap, key: &str) -> Result<FlightId, StatusCode> {
    recheck(state, headers)?;
    entry::identifier(key)
        .map(FlightId)
        .map_err(|_| StatusCode::BAD_REQUEST)
}

fn status(error: FlightError) -> StatusCode {
    match error {
        FlightError::Missing => StatusCode::NOT_FOUND,
        _ => INTERNAL,
    }
}

pub(super) async fn sheet(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Path(key): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let id = identify(&state, &headers, &key)?;
    // No host template or label lookup on this route, even after reveal.
    let result = load_flight(&pool, id)
        .await
        .map_err(status)
        .map(|flight| flight_sheet::render(flight.blind_sheet()));
    recheck(&state, &headers)?;
    Ok(Html(result?).into_response())
}

pub(super) async fn host(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Path(key): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let id = identify(&state, &headers, &key)?;
    let result = pouring_order(&pool, id).await;
    recheck(&state, &headers)?;
    Ok(Html(result?).into_response())
}

async fn pouring_order(pool: &SqlitePool, id: FlightId) -> Result<String, StatusCode> {
    let mut tx = pool.begin().await.map_err(|_| INTERNAL)?;
    let flight = load_flight_in(&mut tx, id).await.map_err(status)?;
    let labels = flight_labels::read(&mut tx, flight.assignments())
        .await
        .map_err(|_| INTERNAL)?;
    tx.commit().await.map_err(|_| INTERNAL)?;
    Ok(render(id, &flight, &labels))
}

fn render(id: FlightId, flight: &SavedFlight, labels: &[Label]) -> String {
    let key = u128::from_be_bytes(id.0);
    let mut body = format!(
        r#"<p>Host only. Bookmark this private page to reopen the draw. Pour into numbered glasses in the order below. Check the bottle IDs and current locations before pouring: saving a draw does not reserve or deduct liquid.</p>
<p>Show only the score sheet to participants. Keep control of this signed-in browser. Do not share the device or link.</p>
<p><a href="/owner/flights/{key:032x}/sheet" target="_blank" rel="noopener noreferrer">Show anonymous score sheet (new tab)</a></p>
<table><caption>Private pouring order</caption><thead><tr><th scope="col">Slot</th><th scope="col">Release and bottle ID</th><th scope="col">Location</th></tr></thead><tbody>"#
    );
    for (index, (bottle, label)) in flight.assignments().iter().zip(labels).enumerate() {
        let slot = index + 1;
        let name = text(&label.name);
        let bottle = u128::from_be_bytes(bottle.0);
        let location = text(label.location.as_deref().unwrap_or("Unknown"));
        let archived = if label.archived {
            "<strong>Archived bottle</strong><br>"
        } else {
            ""
        };
        let _ = write!(
            body,
            r#"<tr><th scope="row">{slot}</th><td class="purchase-values">{archived}{name}<br><code>{bottle:032x}</code></td><td class="purchase-values">{location}</td></tr>"#
        );
    }
    body.push_str(r#"</tbody></table><p><a href="/owner/flights">Set up another flight</a></p>"#);
    document("Private flight", &body)
}
