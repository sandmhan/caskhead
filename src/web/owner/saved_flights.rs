//! Private index of already saved draws. The index never loads assignments or scores.
use super::{Reply, Shared, collection::text, entry, flights, recheck};
use crate::storage::flight_read::{self, FlightSummary};
use axum::{
    Extension,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use sqlx::SqlitePool;
use std::fmt::Write as _;

pub(super) const PATH: &str = "/owner/saved-flights";
const PAGE_SIZE: usize = 10;

pub(super) async fn first(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    page(&state, &pool, &headers, None).await
}

pub(super) async fn older(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Path(before): Path<String>,
    headers: HeaderMap,
) -> Reply {
    page(&state, &pool, &headers, Some(&before)).await
}

async fn page(
    state: &Shared,
    pool: &SqlitePool,
    headers: &HeaderMap,
    before: Option<&str>,
) -> Reply {
    recheck(state, headers)?;
    let before = before
        .map(entry::identifier)
        .transpose()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    let result = flight_read::page(pool, before).await;
    // A sign-out or an expired session takes precedence even on a failed read.
    let (_, desktop) = entry::page_session(state, headers)?;
    let rows = result.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Html(render(&rows, before.is_some(), desktop)).into_response())
}

fn render(rows: &[FlightSummary], older_page: bool, desktop: bool) -> String {
    let setup = flights::PATH;
    let mut body = format!(
        r#"<p>Host only. Reopen a saved draw without drawing again.</p>
<p><a href="{setup}">Set up a blind flight</a></p>"#
    );
    if rows.is_empty() {
        let message = if older_page {
            "No older saved flights."
        } else {
            "No saved flights yet."
        };
        let _ = write!(body, "<p>{message}</p>");
    } else {
        body.push_str(r#"<ul class="saved-flights" role="list">"#);
        for row in rows.iter().take(PAGE_SIZE) {
            let key = u128::from_be_bytes(row.id);
            let created_at = text(&row.created_at);
            let slot_count = row.slot_count;
            let status = if row.revealed {
                "Revealed"
            } else {
                "Not revealed"
            };
            // Dates can coincide. Include the flight key in the link text so
            // each link is identifiable even outside the surrounding list item.
            let _ = write!(
                body,
                r#"<li>Saved (UTC): {created_at} · {slot_count} glasses · {status}
<a href="{setup}/{key:032x}">Open private flight {key:032x}</a></li>"#
            );
        }
        body.push_str("</ul>");
    }
    let has_older = rows.len() > PAGE_SIZE;
    if older_page || has_older {
        body.push_str(r#"<nav aria-label="Saved flight pages">"#);
        if older_page {
            let _ = write!(body, r#"<a href="{PATH}">Newest flights</a>"#);
        }
        if has_older {
            // The extra row is only a lookahead. The cursor excludes the last visible row.
            let key = u128::from_be_bytes(rows[PAGE_SIZE - 1].id);
            let _ = write!(body, r#"<a href="{PATH}/{key:032x}">Older flights</a>"#);
        }
        body.push_str("</nav>");
    }
    flights::document("Saved flights", &body, desktop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(key: u128, created_at: &str, revealed: bool) -> FlightSummary {
        FlightSummary {
            id: key.to_be_bytes(),
            created_at: created_at.to_owned(),
            slot_count: 3,
            revealed,
        }
    }

    #[test]
    fn empty_index_offers_setup_and_an_empty_older_page_links_back_to_newest() {
        let empty = render(&[], false, true);
        assert!(empty.contains("<h1>Saved flights</h1>"));
        assert!(empty.contains("No saved flights yet."));
        assert!(empty.contains(r#"href="/owner/flights">Set up a blind flight"#));
        assert!(empty.contains(">Desktop settings</a>"));
        assert!(!empty.contains("Open private flight"));
        assert!(!empty.contains("Older flights"));
        let older = render(&[], true, false);
        assert!(older.contains("No older saved flights."));
        assert!(older.contains(r#"href="/owner/saved-flights">Newest flights"#));
        assert!(older.contains(">Owner session</a>"));
    }

    #[test]
    fn same_time_flights_have_distinct_private_links_and_escaped_summaries() {
        let rows = [
            summary(2, "<date> & time", true),
            summary(1, "<date> & time", false),
        ];
        let html = render(&rows, false, false);
        for key in [2, 1] {
            assert!(html.contains(&format!(
                r#"href="/owner/flights/{key:032x}">Open private flight {key:032x}</a>"#
            )));
        }
        assert!(html.contains("&lt;date&gt; &amp; time · 3 glasses · Revealed"));
        assert!(html.contains("&lt;date&gt; &amp; time · 3 glasses · Not revealed"));
        for absent in [
            "<date>",
            "<form",
            "data-csrf",
            "/sheet",
            "/results",
            "Score",
            "Bottle ID",
            "Location",
        ] {
            assert!(!html.contains(absent), "unexpected {absent:?} in the index");
        }
    }

    #[test]
    fn older_link_uses_the_last_visible_flight_without_showing_the_lookahead() {
        let rows: Vec<_> = (1..=11)
            .rev()
            .map(|key| summary(key, "same time", false))
            .collect();
        assert!(!render(&rows[..10], false, true).contains("Older flights"));
        let html = render(&rows, false, true);
        assert_eq!(html.matches("Open private flight ").count(), 10);
        assert!(html.contains(&format!(
            r#"href="/owner/saved-flights/{:032x}">Older flights"#,
            2
        )));
        assert!(!html.contains(&format!(r#"href="/owner/flights/{:032x}""#, 1)));
    }
}
