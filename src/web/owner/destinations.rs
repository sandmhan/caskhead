//! Authenticated navigation only. Specialist records stay in their own documents.
use super::{Access, Reply, Shared, authenticate};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode, Uri},
    response::{Html, IntoResponse},
};
use std::time::Instant;

const TOOLS: &str = r#"
<p>Private workspace · independent of collection filters</p>
<section><h2>Blind flights</h2><p>Choose opened bottles and save a private pouring order. Show guests only the numbered score sheet. Revealing names locks the scores.</p>
<a href="/owner/flights">Set up a flight</a> <a href="/owner/saved-flights">Saved flights</a></section>
<section><h2>Infinity bottles</h2><p>Move liquid from a purchase into a blend. Check its strength, composition and permanent ledger. Withdrawals don’t refill the sources.</p>
<a href="/owner/infinity">Open infinity bottles</a></section>
<section><h2>Collectible sets</h2><p>Arrange slots and link individual purchases. An archived purchase keeps its place but doesn’t count toward completion.</p>
<a href="/owner/sets">Manage sets</a></section>"#;

pub(super) async fn page(State(state): State<Shared>, headers: HeaderMap, uri: Uri) -> Reply {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    authenticate(&mut access, &headers, Instant::now())?;
    let desktop = matches!(*access, Access::Desktop { .. });
    let account = if desktop {
        "Desktop settings"
    } else {
        "Owner session"
    };
    let (import, export, backup) = if desktop && cfg!(target_os = "macos") {
        (
            "File selection and downloads are unavailable here. Use the separate browser service for files.",
            "Preview release details for all matches. Use the separate browser service to print or download CSV.",
            "Backup availability",
        )
    } else {
        (
            r#"<a href="/owner/import">Preview CSV</a>"#,
            "Print release details or download private CSV for all matches, across pages.",
            "Backup settings",
        )
    };
    let (title, content, tools, transfers) = if uri.path() == "/owner/ui/tools" {
        (
            "Collector tools",
            TOOLS.to_owned(),
            r#" aria-current="page""#,
            "",
        )
    } else {
        (
            "Transfers",
            format!(
                r#"
<p>Keep files in a private location outside your data folder.</p>
<section><h2>Full backup</h2><p>A private, unencrypted ZIP of the database and photos. Includes archived bottles and notes regardless of filters. Verify and restore with the command line only.</p>
<a href="/owner#full-backup">{backup}</a></section>
<section><h2>Bring in purchases</h2><p>Back up first. Preview raw Caskhead CSV, then reject or skip existing purchases. No overwrites. CSV omits photos, tastings and collector records.</p>{import}</section>
<section><h2>Print or export</h2><p>Check applied filters in Collection. {export} JSON transfer is command-line only.</p>
<a href="/owner/collection">Review collection scope</a></section>"#
            ),
            "",
            r#" aria-current="page""#,
        )
    };
    Ok(Html(format!(r##"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title} · Caskhead</title><script src="/owner/history.js"></script>
<link rel="stylesheet" href="/owner/ui/assets/owner.css"><script src="/owner/ui/assets/appearance.js"></script></head>
<body><header><strong>Caskhead</strong><nav aria-label="Cellar navigation"><a class="skip" href="#content">Skip to content</a><a href="/owner/collection">Collection</a><a href="/owner/ui/overview">Overview</a><a{tools} href="/owner/ui/tools">Collector tools</a><a{transfers} href="/owner/ui/transfers">Transfers</a><a href="/owner">{account}</a></nav></header>
<main id="content" tabindex="-1" class="destinations"><h1>{title}</h1>{content}</main></body></html>"##)).into_response())
}
