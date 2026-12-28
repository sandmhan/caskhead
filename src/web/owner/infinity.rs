//! Native owner pages for saved blends. Only opaque container IDs and page numbers are in URLs.
use super::{
    Reply, Shared, bottle_id::BottleIds, collection::text, entry, flights::document,
    infinity_command, infinity_summary, recheck,
};
use crate::storage::{
    infinity_pages::{self, PAGE_SIZE},
    infinity_read, infinity_sources,
};
use axum::{
    Extension,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse},
};
use sqlx::SqlitePool;
use std::{collections::HashMap, fmt::Write as _};

const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const MISSING: StatusCode = StatusCode::NOT_FOUND;
type Params = HashMap<String, String>;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("infinity.js"),
    )
}

fn page(params: &Params, name: &str) -> Result<u32, StatusCode> {
    let Some(raw) = params.get(name) else {
        return Ok(1);
    };
    raw.parse::<u32>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == *raw)
        .ok_or(StatusCode::BAD_REQUEST)
}

fn links(body: &mut String, label: &str, number: u32, more: bool, url: impl Fn(u32) -> String) {
    if number == 1 && !more {
        return;
    }
    let _ = write!(body, r#"<nav aria-label="{label} pages">"#);
    if number > 1 {
        let _ = write!(
            body,
            r#"<a rel="prev" href="{}">Previous {label}</a> "#,
            url(number - 1)
        );
    }
    if more && let Some(next) = number.checked_add(1) {
        let _ = write!(
            body,
            r#"<a rel="next" href="{}">Next {label}</a>"#,
            url(next)
        );
    }
    body.push_str("</nav>");
}

fn controls(id: &str) -> String {
    format!(
        r#"</fieldset></form>
<noscript><p>Enable JavaScript to review and save changes.</p></noscript>
<section id="review" hidden><h2 tabindex="-1">Review before saving</h2><p class="purchase-values"></p>
<div class="review-actions">
<button type="button" id="edit">Edit</button> <button type="button" id="confirm">Confirm and save</button>
</div></section>
<p role="alert" tabindex="-1" id="problem"></p><p role="status" id="progress"></p>
<p hidden id="check"><a href="/owner/infinity/{id}">Check saved ledger</a></p>
<script type="module" src="/owner/infinity.js"></script>"#
    )
}

pub(super) async fn index(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Path(params): Path<Params>,
    headers: HeaderMap,
) -> Reply {
    recheck(&state, &headers)?;
    let number = page(&params, "page")?;
    let result = async {
        let mut db = pool.acquire().await?;
        infinity_pages::containers(&mut db, number).await
    }
    .await;
    let (csrf, desktop) = entry::page_session(&state, &headers)?;
    let rows = result.map_err(|_| INTERNAL)?;
    if number > 1 && rows.is_empty() {
        return Err(MISSING);
    }
    let draft = entry::draft::<16>()?;
    let mut body = format!(
        r#"<form method="post" action="/owner/infinity" hidden id="blend" data-csrf="{csrf}" data-infinity="{draft}">
<fieldset><legend>New infinity bottle</legend><div class="fields">
<label>Name (up to 512 UTF-8 bytes)<input name="name" maxlength="512"></label>
<label>Capacity (whole mL)<input name="capacity_ml" inputmode="numeric"></label></div>
<button type="button" id="create">Review new bottle</button>"#
    );
    body.push_str(&controls(&draft));
    let _ = write!(body, "<h2>Saved bottles · page {number}</h2>");
    if rows.is_empty() {
        body.push_str("<p>No bottles on this page.</p>");
    } else {
        body.push_str(r#"<ul class="ledger-records" role="list">"#);
        for row in rows.iter().take(PAGE_SIZE) {
            let id = u128::from_be_bytes(row.id);
            let _ = write!(
                body,
                r#"<li><a class="purchase-values" href="/owner/infinity/{id:032x}">{}</a><p>{} mL capacity</p><p class="bottle-id">Infinity ID: {id:032x}</p></li>"#,
                text(&row.name),
                row.capacity_ml
            );
        }
        body.push_str("</ul>");
    }
    links(&mut body, "bottles", number, rows.len() > PAGE_SIZE, |n| {
        format!("/owner/infinity/page/{n}")
    });
    Ok(Html(document("Infinity bottles", &body, desktop)).into_response())
}

struct Detail {
    stored: infinity_read::Stored,
    entries: Vec<infinity_pages::Entry>,
    choices: Vec<infinity_sources::Choice>,
}

async fn read(
    pool: &SqlitePool,
    id: [u8; 16],
    ledger: u32,
    sources: u32,
) -> Result<Detail, StatusCode> {
    // The reviewed header, composition, page of events and live choices must agree.
    let mut tx = pool.begin().await.map_err(|_| INTERNAL)?;
    let stored = infinity_read::read(&mut tx, id)
        .await
        .map_err(|_| INTERNAL)?
        .ok_or(MISSING)?;
    let entries = infinity_pages::entries(&mut tx, id, ledger)
        .await
        .map_err(|_| INTERNAL)?;
    let choices = infinity_sources::choices(&mut tx, sources)
        .await
        .map_err(|_| INTERNAL)?;
    tx.commit().await.map_err(|_| INTERNAL)?;
    Ok(Detail {
        stored,
        entries,
        choices,
    })
}

pub(super) async fn detail(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Path(params): Path<Params>,
    headers: HeaderMap,
) -> Reply {
    recheck(&state, &headers)?;
    let id = infinity_command::lower_id(params.get("id").ok_or(MISSING)?)
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    let shares = page(&params, "shares")?;
    let ledger = page(&params, "ledger")?;
    let sources = page(&params, "sources")?;
    let result = read(&pool, id, ledger, sources).await;
    let (csrf, desktop) = entry::page_session(&state, &headers)?;
    if desktop && matches!(result, Err(MISSING)) {
        return super::flights::missing_readback(id, "Infinity ID", "/owner/infinity");
    }
    let Detail {
        stored,
        entries,
        choices,
    } = result?;
    if (ledger > 1 && entries.is_empty()) || (sources > 1 && choices.is_empty()) {
        return Err(MISSING);
    }
    let key = format!("{:032x}", u128::from_be_bytes(id));
    let root = format!("/owner/infinity/{key}");
    let mut body = String::from(r#"<p><a href="/owner/infinity">All infinity bottles</a></p>"#);
    body.push_str(
        &infinity_summary::render(&stored.name, &stored.blend, shares as usize).ok_or(MISSING)?,
    );
    let _ = write!(
        body,
        "<dl><dt>Revision</dt><dd>{}</dd></dl>",
        stored.revision
    );
    let pages = stored
        .blend
        .composition()
        .len()
        .div_ceil(infinity_summary::PAGE_SIZE);
    links(
        &mut body,
        "contributions",
        shares,
        pages > shares as usize,
        |n| format!("{root}/{n}/{ledger}/{sources}"),
    );
    body.push_str("<p>Strength and shares are rounded for display only. Each addition retains its original label and strength.</p>");
    let can_add = stored.blend.remaining_ml() < stored.blend.capacity_ml()
        && stored.blend.composition().len() < crate::domain::infinity::MAX_COMPONENTS;
    editor(&mut body, &stored, &choices, &key, &csrf, can_add);
    if can_add {
        links(
            &mut body,
            "sources",
            sources,
            choices.len() > PAGE_SIZE,
            |n| format!("{root}/{shares}/{ledger}/{n}"),
        );
    }
    history(&mut body, &entries, ledger);
    links(
        &mut body,
        "entries",
        ledger,
        entries.len() > PAGE_SIZE,
        |n| format!("{root}/{shares}/{n}/{sources}"),
    );
    Ok(Html(document("Infinity bottle", &body, desktop)).into_response())
}

fn editor(
    body: &mut String,
    stored: &infinity_read::Stored,
    choices: &[infinity_sources::Choice],
    key: &str,
    csrf: &str,
    can_add: bool,
) {
    let volume = stored.blend.remaining_ml();
    let space = stored.blend.capacity_ml() - volume;
    let revision = stored.revision;
    body.push_str("<h2>Change the blend</h2><p>Additions deduct liquid from opened, unarchived bottles with known strength. Withdrawals remove a proportional share of every contribution. Saved entries cannot be edited.</p>");
    if stored.blend.composition().len() >= crate::domain::infinity::MAX_COMPONENTS {
        body.push_str(
            "<p>Contribution limit reached. Drain completely to reset contributions.</p>",
        );
    } else if space == 0 {
        body.push_str("<p>The blend is full. Withdraw liquid before adding more.</p>");
    } else if choices.is_empty() {
        body.push_str("<p>No eligible bottles on this page.</p>");
    }
    if volume == 0 && choices.is_empty() {
        return;
    }
    let preview = if crate::web::candidate() {
        " data-preview-volume"
    } else {
        ""
    };
    let _ = write!(
        body,
        r#"<form method="post" action="/owner/infinity" hidden id="blend"{preview} data-csrf="{csrf}" data-infinity="{key}" data-revision="{revision}" data-volume="{volume}" data-space="{space}">
<fieldset><legend>Review a measured pour</legend>"#
    );
    if can_add && !choices.is_empty() {
        body.push_str("<fieldset><legend>Source for additions only</legend>");
        let shown = choices.iter().take(PAGE_SIZE);
        let ids = BottleIds::new(shown.clone().map(|choice| choice.id));
        for (index, choice) in shown.enumerate() {
            let id = u128::from_be_bytes(choice.id);
            let reference = ids.disclosure(choice.id, Some(index));
            let bp = choice.abv_bp;
            let ml = choice.remaining_ml;
            let _ = write!(
                body,
                r#"<div class="bottle-choice"><label class="ledger-choice"><input type="radio" name="source" value="{id:032x}" data-bottle-revision="{}" data-release-revision="{}" data-remaining="{ml}" aria-describedby="bottle-ref-{index}"><span class="purchase-values">{} · {}.{:02}% ABV · {ml} mL left · Location: {}</span></label>{reference}</div>"#,
                choice.bottle_revision,
                choice.release_revision,
                text(&choice.name),
                bp / 100,
                bp % 100,
                text(choice.location.as_deref().unwrap_or("Unknown"))
            );
        }
        body.push_str("</fieldset>");
    }
    body.push_str(r#"<div class="fields"><label>Amount (whole mL)<input inputmode="numeric" name="volume_ml"></label></div>"#);
    if can_add && !choices.is_empty() {
        body.push_str(r#"<button type="button" id="add">Review addition</button> "#);
    }
    if volume > 0 {
        body.push_str(r#"<button type="button" id="withdraw">Review withdrawal</button>"#);
    }
    body.push_str(&controls(key));
}

fn history(body: &mut String, entries: &[infinity_pages::Entry], page: u32) {
    body.push_str("<h2>Ledger</h2>");
    if entries.is_empty() {
        body.push_str("<p>No entries on this page.</p>");
        return;
    }
    let _ = write!(
        body,
        r#"<table><caption>Newest first · page {page}</caption><thead><tr><th scope="col">Entry</th><th scope="col">Change</th><th scope="col">Amount</th></tr></thead><tbody>"#
    );
    for item in entries.iter().take(PAGE_SIZE) {
        let label = match (&item.source_name, item.abv_bp) {
            (Some(name), Some(bp)) => {
                format!("Added {} · {}.{:02}% ABV", text(name), bp / 100, bp % 100)
            }
            _ => String::from("Withdrew"),
        };
        let _ = write!(
            body,
            r#"<tr><th scope="row">{}</th><td class="purchase-values">{label}</td><td>{} mL</td></tr>"#,
            item.position, item.volume_ml
        );
    }
    body.push_str("</tbody></table>");
}
