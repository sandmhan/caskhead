//! Read-only collection analytics on the native owner listener.
use super::{
    Reply, Shared, authenticate, bottle_id::BottleIds, collection::text, dashboard_catalog,
    dashboard_inventory, dashboard_tastings, recheck,
};
use crate::application::analytics::{
    AnalyticsSnapshot, FlavorCount, RecentEntry, dashboard_snapshot,
    insights::{CollectionInsights, LOW_ML, MIN_RATING_TENTHS},
};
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
    serve(state, pool, headers, legacy).await
}

type Snapshot = (AnalyticsSnapshot, CollectionInsights);

#[cfg(feature = "owner-ui")]
pub(super) async fn overview(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    serve(state, pool, headers, overview_document).await
}

async fn serve(
    state: Shared,
    pool: SqlitePool,
    headers: HeaderMap,
    view: fn(Option<&Snapshot>) -> String,
) -> Reply {
    let desktop = {
        let mut access = state
            .lock()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        authenticate(&mut access, &headers, Instant::now())?;
        matches!(*access, super::Access::Desktop { .. })
    };
    let snapshot = dashboard_snapshot(&pool).await.ok();
    let status = if snapshot.is_some() {
        StatusCode::OK
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    let html = super::entry::editor_links(view(snapshot.as_ref()), desktop);
    // Do not hold the session lock across I/O. Sign-out or expiry during the
    // read takes precedence over either a populated dashboard or a storage error.
    recheck(&state, &headers)?;
    Ok((status, Html(html)).into_response())
}

fn references(report: &AnalyticsSnapshot, collection_insights: &CollectionInsights) -> BottleIds {
    BottleIds::new(
        report
            .recent
            .iter()
            .map(|entry| entry.bottle_id.0)
            .chain(
                collection_insights
                    .suggestion
                    .iter()
                    .map(|item| item.bottle.bottle_id.0),
            )
            .chain(
                collection_insights
                    .low_bottles
                    .iter()
                    .map(|item| item.bottle.bottle_id.0),
            ),
    )
}

fn legacy(snapshot: Option<&Snapshot>) -> String {
    let Some((report, collection_insights)) = snapshot else {
        return document(
            "Dashboard unavailable",
            r#"<p>The collection summary could not be read.</p><p><a href="/owner/dashboard">Try the dashboard again</a></p>"#,
        );
    };
    let ids = references(report, collection_insights);
    document(
        "Collection dashboard",
        &format!(
            "<p class=\"ledger-lead\">All nonarchived bottles and their tasting notes. Collection filters do not apply.</p>\n{}\n{}\n{}\n{}\n{}",
            insights(&report.tastings.top_flavors, collection_insights, &ids),
            dashboard_inventory::render(report),
            recent(&report.recent, &ids),
            dashboard_catalog::render(report),
            dashboard_tastings::render(report),
        ),
    )
}

#[cfg(feature = "owner-ui")]
pub(super) fn overview_document(snapshot: Option<&Snapshot>) -> String {
    let content = if let Some((report, insight)) = snapshot {
        let ids = references(report, insight);
        let lookup = if report.recent.is_empty() {
            ""
        } else {
            " · Your filters stay in place. Expand a Bottle ID to copy it. Clear conflicting filters before looking it up in Filters &amp; sort."
        };
        format!(
            r#"<div class="bar"><h1>Overview</h1><a class="primary" href="/owner/new">Add bottle</a></div>
<p>All nonarchived bottles and their tasting notes. Collection filters do not apply.</p>
{}
<div class="overview-pair">{}<section class="insights"><h2>Collection insights</h2>{}
<p><a href="/owner/collection">Go to collection</a>{lookup}</p></section></div>
<section><h2>Cost and proof</h2>{}</section>
{}
{}
<p>Flavor counts show how often a tag appears in tasting notes, not how much you liked it.</p>"#,
            dashboard_inventory::counts(&report.inventory),
            recent(&report.recent, &ids),
            recommendations(insight, &ids),
            dashboard_inventory::breakdown(&report.inventory),
            dashboard_catalog::render(report),
            dashboard_tastings::render(report)
        )
    } else {
        String::from(
            r#"<h1>Overview unavailable</h1><p>The whole collection couldn’t be read. No totals are shown.</p><a href="/owner/ui/overview">Try again</a>"#,
        )
    };
    format!(
        r##"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>Overview · Caskhead</title>
<script src="/owner/history.js"></script><script defer src="/owner/bottle-id.js"></script>
<link rel="stylesheet" href="/owner/ui/assets/owner.css"><script src="/owner/ui/assets/appearance.js"></script></head>
<body><header><strong>Caskhead</strong><nav aria-label="Cellar navigation"><a class="skip" href="#overview">Skip to content</a><a href="/owner/collection">Collection</a><a aria-current="page" href="/owner/ui/overview">Overview</a><a href="/owner/ui/tools">Collector tools</a><a href="/owner/ui/transfers">Transfers</a><a href="/owner">Settings</a></nav></header>
<main id="overview" tabindex="-1">{content}<footer><a href="/owner/dashboard">Open original dashboard</a></footer></main></body></html>"##
    )
}

fn document(title: &'static str, content: &str) -> String {
    format!(
        r##"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Caskhead</title>
<link rel="stylesheet" href="/owner/collection.css">
<script src="/owner/history.js"></script>
<script defer src="/owner/bottle-id.js"></script></head>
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

fn insights(flavors: &[FlavorCount], report: &CollectionInsights, ids: &BottleIds) -> String {
    let mut html = String::from("<section><h2>Collection insights</h2><h3>Taste profile</h3>");
    if flavors.is_empty() {
        html.push_str(
            "<p>No flavor tags recorded. Add tags to a tasting note to start your profile.</p>",
        );
    } else {
        html.push_str(
            "<p>Your most frequently recorded flavor tags, not necessarily favorites:</p><ul>",
        );
        for flavor in flavors.iter().take(3) {
            let tag = text(&flavor.tag);
            let count = flavor.note_count;
            let suffix = if count == 1 { "" } else { "s" };
            let _ = write!(
                html,
                r#"<li class="purchase-values">{tag}: {count} note{suffix}</li>"#
            );
        }
        html.push_str("</ul>");
    }
    html.push_str(&recommendations(report, ids));
    if report.suggestion.is_some() || !report.low_bottles.is_empty() {
        html.push_str(r#"<p><a href="/owner/collection">Go to collection</a>. Clear other filters if needed and look up the exact Bottle ID under Advanced filters.</p>"#);
    }
    html.push_str("</section>");
    html
}

fn recommendations(report: &CollectionInsights, ids: &BottleIds) -> String {
    let mut html = String::from("<h3>Revisit a highly rated bottle</h3>");
    if let Some(suggestion) = &report.suggestion {
        let name = text(&suggestion.bottle.name);
        let id_ref = ids.disclosure(suggestion.bottle.bottle_id.0, None);
        let rating = rating(suggestion.rating_tenths);
        let _ = write!(
            html,
            r#"<p class="purchase-values">{name} received {rating}/10, the highest recorded rating among your open bottles. Revisit it or compare its tasting notes.</p>{id_ref}"#,
        );
    } else {
        let minimum = rating(MIN_RATING_TENTHS);
        let _ = write!(
            html,
            "<p>No open bottle has a recorded rating of {minimum}/10 or higher. Unrated notes do not count.</p>"
        );
    }
    html.push_str("<h3>Open bottles running low</h3>");
    if report.low_bottles.is_empty() {
        let _ = write!(
            html,
            "<p>No open bottles have {LOW_ML} mL or less recorded.</p>"
        );
    } else {
        let _ = write!(
            html,
            r#"<p>Showing {} of {} open bottles with {LOW_ML} mL or less recorded, lowest volume first.</p>
<table><caption>Low remaining volume</caption><thead><tr><th scope="col">Release</th><th scope="col">Bottle ID</th><th scope="col">Remaining (mL)</th></tr></thead><tbody>"#,
            report.low_bottles.len(),
            report.low_count,
        );
        for low in &report.low_bottles {
            let name = text(&low.bottle.name);
            let id_ref = ids.disclosure(low.bottle.bottle_id.0, None);
            let _ = write!(
                html,
                r#"<tr><th scope="row" class="purchase-values">{name}</th><td>{id_ref}</td><td>{}</td></tr>"#,
                low.remaining_ml,
            );
        }
        html.push_str("</tbody></table><p>Check these bottles and update their recorded contents if needed.</p>");
    }
    html
}

fn rating(tenths: u8) -> String {
    format!("{}.{}", tenths / 10, tenths % 10)
}

fn recent(entries: &[RecentEntry], ids: &BottleIds) -> String {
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
            let id_ref = ids.disclosure(entry.bottle_id.0, None);
            let _ = write!(
                html,
                r#"<tr><th scope="row" class="purchase-values">{name}</th><td>{id_ref}</td></tr>"#,
            );
        }
        html.push_str("</tbody></table>");
    }
    html.push_str("</section>");
    html
}

#[cfg(test)]
mod tests {
    use super::{BottleIds, recent};
    use crate::{application::analytics::RecentEntry, domain::BottleId};

    #[test]
    fn insights_explain_empty_inputs_and_escape_saved_names_and_tags() {
        use crate::application::analytics::{
            FlavorCount,
            insights::{CollectionInsights, LowBottle, Suggestion},
        };
        let empty = super::insights(&[], &CollectionInsights::default(), &BottleIds::new([]));
        assert!(empty.contains("No flavor tags recorded"));
        assert!(empty.contains("No open bottle has a recorded rating of 8.0/10 or higher"));
        assert!(empty.contains("No open bottles have 75 mL or less recorded"));
        assert!(!empty.contains("<table>"));

        let bottle = || RecentEntry {
            bottle_id: BottleId(42_u128.to_be_bytes()),
            name: "<Rye> & oak".into(),
        };
        let html = super::insights(
            &[FlavorCount {
                tag: "<oak>".into(),
                note_count: 2,
            }],
            &CollectionInsights {
                low_count: 6,
                low_bottles: vec![LowBottle {
                    bottle: bottle(),
                    remaining_ml: 75,
                }],
                suggestion: Some(Suggestion {
                    bottle: bottle(),
                    rating_tenths: 83,
                }),
            },
            &BottleIds::new([bottle().bottle_id.0]),
        );
        assert!(html.contains("&lt;oak&gt;: 2 notes"));
        assert_eq!(html.matches("&lt;Rye&gt; &amp; oak").count(), 2);
        assert!(!html.contains("<Rye>") && !html.contains("<oak>"));
        assert!(html.contains("8.3/10"));
        assert!(html.contains("Showing 1 of 6"));
        assert!(html.contains("0000000000000000000000000000002a"));
        assert!(html.contains(r#"href="/owner/collection""#));
    }

    #[test]
    fn recent_keeps_purchases_distinct_in_snapshot_order_and_escapes_names() {
        let entries = [2_u128, 1].map(|id| RecentEntry {
            bottle_id: BottleId(id.to_be_bytes()),
            name: "<Rye>\n &  oak".into(),
        });
        let html = recent(
            &entries,
            &BottleIds::new(entries.iter().map(|entry| entry.bottle_id.0)),
        );
        assert_eq!(html.matches("&lt;Rye&gt;\n &amp;  oak").count(), 2);
        assert!(!html.contains("<Rye>"));
        let position = |id| {
            html.find(&format!(r#"<p class="bottle-id">Bottle ID: {id:032x}</p>"#))
                .unwrap()
        };
        assert!(position(2) < position(1));
    }
}
