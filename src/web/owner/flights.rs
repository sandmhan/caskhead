//! Native, host-operated flight setup, private pouring order and anonymous display.
use super::{
    Reply, Shared, bottle_id::BottleIds, collection::text, entry, flight_controls, flight_sheet,
    recheck,
};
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
use std::fmt::Write as _;

pub(super) const PATH: &str = "/owner/flights";
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("flights.js"),
    )
}

pub(super) async fn actions() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("flight_actions.js"),
    )
}

pub(super) async fn setup(State(state): State<Shared>, headers: HeaderMap) -> Reply {
    let (csrf, desktop) = entry::page_session(&state, &headers)?;
    let form = entry::render_form(include_str!("flights.html"), &csrf, &entry::draft::<16>()?);
    Ok(Html(document("Set up a blind flight", &form, desktop)).into_response())
}

// An explicit check can race a pending creation. A bare 404 strands the native
// window, which has no browser controls. Keep the status and offer only reads.
pub(super) fn missing_readback(id: [u8; 16], label: &'static str, list: &'static str) -> Reply {
    let id = u128::from_be_bytes(id);
    let body = format!(
        r#"<p class="purchase-values">{label}: {id:032x}</p>
<p>No match yet. This does not prove the save failed. Do not resubmit.</p>
<p>Note the ID and <a href="{list}">check the saved list</a> in the same collection.</p>"#
    );
    let page = document("Record not found", &body, true);
    Ok((StatusCode::NOT_FOUND, Html(page)).into_response())
}

// Only private collector tools use this shell; the flight displays have their own documents.
pub(super) fn document(title: &str, body: &str, desktop: bool) -> String {
    let owner_label = if desktop {
        "Desktop settings"
    } else {
        "Owner session"
    };
    let (appearance, parent) = if crate::web::candidate() {
        (
            super::APPEARANCE,
            r#"<a href="/owner/ui/tools">Collector tools</a>"#,
        )
    } else {
        ("", "")
    };
    let draft_links_mode = super::draft_links_mode(desktop);
    let draft_links = super::DRAFT_LINKS_TEMPLATE;
    format!(
        r##"<!doctype html>
<html lang="en"{draft_links_mode}><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Caskhead</title>
<link rel="stylesheet" href="/owner/collection.css">
<script src="/owner/history.js"></script>
<script defer src="/owner/draft-links.js"></script>
<script defer src="/owner/bottle-id.js"></script>{appearance}</head>
<body><header class="cellar-header dashboard collector-header"><strong>Caskhead</strong>
<nav class="cellar-nav" aria-label="Cellar navigation">
<a class="cellar-skip" href="#collector-content">Skip to content</a>
<a href="/owner/collection">Collection</a>
{parent}<a href="/owner">{owner_label}</a>
</nav></header>
<main class="dashboard" id="collector-content" tabindex="-1"><h1>{title}</h1>
{body}
</main>
{draft_links}
</body></html>"##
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
    let result = labelled_order(&pool, id, Display::Host).await;
    let (csrf, desktop) = entry::page_session(&state, &headers)?;
    if desktop && matches!(result, Err(StatusCode::NOT_FOUND)) {
        return missing_readback(id.0, "Flight ID", super::saved_flights::PATH);
    }
    let (flight, labels) = result?;
    Ok(Html(render(id, &flight, &labels, &csrf, desktop)).into_response())
}

pub(super) async fn results(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Path(key): Path<String>,
    headers: HeaderMap,
) -> Reply {
    let id = identify(&state, &headers, &key)?;
    let result = labelled_order(&pool, id, Display::Results).await;
    recheck(&state, &headers)?;
    let (flight, labels) = result?;
    let mut body = String::from(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Flight results · Caskhead</title>
<link rel="stylesheet" href="/owner/collection.css">
<script src="/owner/history.js"></script></head>
<body><main class="dashboard"><h1>Flight results</h1>
<table><caption>Revealed glasses</caption><thead><tr><th scope="col">Slot</th><th scope="col">Release</th><th scope="col">Score out of 10</th></tr></thead><tbody>"#,
    );
    for (index, (label, rating)) in labels.iter().zip(flight.blind_sheet().scores()).enumerate() {
        let slot = index + 1;
        let name = text(&label.name);
        let score = rating.map_or_else(|| "Not scored".to_owned(), |r| r.to_string());
        let _ = write!(
            body,
            r#"<tr><th scope="row">{slot}</th><td class="purchase-values">{name}</td><td>{score}</td></tr>"#
        );
    }
    body.push_str("</tbody></table></main></body></html>");
    Ok(Html(body).into_response())
}

enum Display {
    Host,
    Results,
}

async fn labelled_order(
    pool: &SqlitePool,
    id: FlightId,
    display: Display,
) -> Result<(SavedFlight, Vec<Label>), StatusCode> {
    let mut tx = pool.begin().await.map_err(|_| INTERNAL)?;
    let flight = load_flight_in(&mut tx, id).await.map_err(status)?;
    // Only the private host page may read labels before the committed reveal.
    if matches!(display, Display::Results) && !flight.revealed() {
        return Err(StatusCode::NOT_FOUND);
    }
    let labels = flight_labels::read(&mut tx, flight.assignments())
        .await
        .map_err(|_| INTERNAL)?;
    tx.commit().await.map_err(|_| INTERNAL)?;
    Ok((flight, labels))
}

fn render(
    id: FlightId,
    flight: &SavedFlight,
    labels: &[Label],
    csrf: &str,
    desktop: bool,
) -> String {
    let key = u128::from_be_bytes(id.0);
    let (bookmark, guidance, target, destination) = if desktop {
        (
            "",
            "Keep control of this window. Use Back to private flight, then reopen the sheet to see saved scores.",
            "",
            "",
        )
    } else {
        (
            " Bookmark this private page to reopen the draw.",
            "Refresh the sheet to see saved scores. Keep control of this signed-in browser.",
            r#" target="_blank" rel="noopener noreferrer""#,
            " (new tab)",
        )
    };
    let mut body = format!(
        r#"<p>Host only.{bookmark} Pour into numbered glasses in the order below. Check the bottle IDs and current locations before pouring: saving a draw does not reserve or deduct liquid.</p>
<p>Until reveal, show only the anonymous score sheet to participants. {guidance} Do not share the device or link.</p>
<p><a href="/owner/flights/{key:032x}/sheet"{target}>Show anonymous score sheet{destination}</a></p>
<table><caption>Private pouring order</caption><thead><tr><th scope="col">Slot</th><th scope="col">Release and bottle ID</th><th scope="col">Location</th></tr></thead><tbody>"#
    );
    let ids = BottleIds::new(flight.assignments().iter().map(|bottle| bottle.0));
    for (index, (bottle, label)) in flight.assignments().iter().zip(labels).enumerate() {
        let slot = index + 1;
        let name = text(&label.name);
        let id_ref = ids.disclosure(bottle.0, None);
        let location = text(label.location.as_deref().unwrap_or("Unknown"));
        let archived = if label.archived {
            "<strong>Archived bottle</strong><br>"
        } else {
            ""
        };
        let _ = write!(
            body,
            r#"<tr><th scope="row">{slot}</th><td class="purchase-values">{archived}{name}{id_ref}</td><td class="purchase-values">{location}</td></tr>"#
        );
    }
    body.push_str("</tbody></table>");
    body.push_str(&flight_controls::render(id, flight, csrf));
    if flight.revealed() {
        let _ = write!(
            body,
            r#"<p><a href="/owner/flights/{key:032x}/results"{target}>Show revealed names and scores{destination}</a></p>"#
        );
    }
    body.push_str(r#"<p><a href="/owner/flights">Set up another flight</a></p>"#);
    document("Private flight", &body, desktop)
}
