//! Read-only collection analytics on the native owner listener.
use super::{
    Reply, Shared, authenticate, collection::text, dashboard_catalog, dashboard_inventory,
    dashboard_tastings, recheck,
};
use crate::application::analytics::{AnalyticsSnapshot, RecentEntry, analytics_snapshot};
use axum::{
    Extension,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
};
use sqlx::SqlitePool;
use std::{fmt::Write as _, time::Instant};

pub(super) async fn page(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    let desktop = {
        let mut access = state
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        authenticate(&mut access, &headers, Instant::now())?;
        matches!(*access, super::Access::Desktop { .. })
    };
    let (status, html) = match analytics_snapshot(&pool).await {
        Ok(report) => (StatusCode::OK, render(&report)),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            document(
                "Dashboard unavailable",
                r#"<p>The collection summary could not be read.</p><p><a href="/owner/dashboard">Try the dashboard again</a></p>"#,
            ),
        ),
    };
    let html = super::entry::editor_links(html, desktop);
    // Do not hold the session lock across I/O. Sign-out or expiry during the
    // read takes precedence over either a populated dashboard or a storage error.
    recheck(&state, &headers)?;
    Ok((status, Html(html)).into_response())
}

fn render(report: &AnalyticsSnapshot) -> String {
    document(
        "Collection dashboard",
        &format!(
            "<p class=\"ledger-lead\">All nonarchived bottles and their tasting notes. Collection filters do not apply.</p>\n{}\n{}\n{}\n{}",
            dashboard_inventory::render(report),
            recent(&report.recent),
            dashboard_catalog::render(report),
            dashboard_tastings::render(report),
        ),
    )
}

fn document(title: &'static str, content: &str) -> String {
    format!(
        r##"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Caskhead</title>
<link rel="stylesheet" href="/owner/collection.css">
<script src="/owner/history.js"></script></head>
<body><header class="cellar-header dashboard"><strong>Caskhead</strong>
<nav class="cellar-nav" aria-label="Cellar navigation">
<a class="cellar-skip" href="#dashboard-content">Skip to content</a>
<a href="/owner/collection">View collection</a>
<a href="/owner">Owner session</a>
</nav></header>
<main class="dashboard" id="dashboard-content" tabindex="-1"><h1>{title}</h1>
{content}
</main></body></html>"##
    )
}

fn recent(entries: &[RecentEntry]) -> String {
    let mut html = String::from("<section><h2>Recent bottles</h2>");
    if entries.is_empty() {
        html.push_str(
            r#"<p>No recent entries.</p><p><a href="/owner/new">Add a sealed bottle</a></p>"#,
        );
    } else {
        html.push_str(
            r#"<p>Up to five bottles, newest added first (not by purchase date).</p>
<table><caption>Recent entries</caption><thead><tr><th scope="col">Release</th><th scope="col">Bottle ID</th></tr></thead><tbody>"#,
        );
        for entry in entries {
            let name = text(&entry.name);
            let id = u128::from_be_bytes(entry.bottle_id.0);
            let _ = write!(
                html,
                r#"<tr><th scope="row" class="purchase-values">{name}</th><td><code class="bottle-id">{id:032x}</code></td></tr>"#,
            );
        }
        html.push_str("</tbody></table>");
    }
    html.push_str("</section>");
    html
}

#[cfg(test)]
mod tests {
    use super::recent;
    use crate::{application::analytics::RecentEntry, domain::BottleId};

    #[test]
    fn recent_keeps_purchases_distinct_in_snapshot_order_and_escapes_names() {
        let entries = [2_u128, 1].map(|id| RecentEntry {
            bottle_id: BottleId(id.to_be_bytes()),
            name: "<Rye>\n &  oak".into(),
        });
        let html = recent(&entries);
        assert_eq!(html.matches("&lt;Rye&gt;\n &amp;  oak").count(), 2);
        assert!(!html.contains("<Rye>"));
        let position = |id| {
            html.find(&format!("<code class=\"bottle-id\">{id:032x}</code>"))
                .unwrap()
        };
        assert!(position(2) < position(1));
    }
}
