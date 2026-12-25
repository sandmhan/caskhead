//! Native owner pages for collectible sets. Only set IDs and page numbers go into paths.
use super::{
    Reply, Shared,
    bottle_id::BottleIds,
    collection::text,
    entry,
    flights::document,
    recheck,
    set_command::{Command, Edit, lower_id},
};
use crate::{
    application::sets,
    domain::collectible_set::{CollectibleSet, SetId},
    storage::{
        set_bottles::{self, BottleLabel, LinkedLabel},
        set_pages, set_read,
    },
};
use axum::{
    Extension,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse},
};
use sqlx::SqlitePool;
use std::{collections::HashMap, fmt::Write as _};

pub(super) const PATH: &str = "/owner/sets";
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
const MISSING: StatusCode = StatusCode::NOT_FOUND;
type Params = HashMap<String, String>;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("sets.js"),
    )
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Edit| &e.csrf)?;
    let (key, command) = edit.validate()?;
    let id = SetId(key);
    let status = match command {
        Command::Create { name, labels } => {
            let labels = labels.iter().map(String::as_str).collect::<Vec<_>>();
            sets::create(&pool, id, &name, &labels)
                .await
                .map_err(entry::save_error)?;
            StatusCode::CREATED
        }
        Command::Link {
            revision,
            position,
            bottle,
            bottle_revision,
            release_revision,
        } => {
            sets::link_reviewed(
                &pool,
                id,
                revision,
                position as usize,
                bottle,
                bottle_revision,
                release_revision,
            )
            .await
            .map_err(entry::save_error)?;
            StatusCode::NO_CONTENT
        }
        Command::Unlink { revision, position } => {
            sets::change_link(&pool, id, revision, position as usize, None)
                .await
                .map_err(entry::save_error)?;
            StatusCode::NO_CONTENT
        }
    };
    Ok(status.into_response())
}

fn page(params: &Params) -> Result<u32, StatusCode> {
    let Some(raw) = params.get("page") else {
        return Ok(1);
    };
    raw.parse::<u32>()
        .ok()
        .filter(|n| *n > 0 && n.to_string() == *raw)
        .ok_or(StatusCode::BAD_REQUEST)
}

fn pager(body: &mut String, path: &str, number: u32, more: bool, label: &str) {
    if number == 1 && !more {
        return;
    }
    let _ = write!(body, r#"<nav aria-label="{label} pages">"#);
    if number > 1 {
        let _ = write!(
            body,
            r#"<a rel="prev" href="{path}/page/{}">Previous {label}</a> "#,
            number - 1
        );
    }
    if more && let Some(next) = number.checked_add(1) {
        let _ = write!(
            body,
            r#"<a rel="next" href="{path}/page/{next}">Next {label}</a>"#
        );
    }
    body.push_str("</nav>");
}

fn controls(key: &str) -> String {
    format!(
        r#"</fieldset></form>
<noscript><p>Enable JavaScript to review and save changes.</p></noscript>
<section id="review" hidden><h2 tabindex="-1">Review before saving</h2><p class="purchase-values"></p>
<div class="review-actions"><button type="button" id="edit">Edit</button> <button type="button" id="confirm">Confirm and save</button></div></section>
<p role="alert" tabindex="-1" id="problem"></p><p role="status" id="progress"></p>
<p hidden id="check"><a href="/owner/sets/{key}">Check saved set</a></p>
<script type="module" src="/owner/sets.js"></script>"#
    )
}

pub(super) async fn index(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Path(params): Path<Params>,
    headers: HeaderMap,
) -> Reply {
    recheck(&state, &headers)?;
    let number = page(&params)?;
    let result = async {
        let mut db = pool.acquire().await?;
        set_pages::headers(&mut db, number).await
    }
    .await;
    let (csrf, desktop) = entry::page_session(&state, &headers)?;
    let rows = result.map_err(|_| INTERNAL)?;
    if number > 1 && rows.is_empty() {
        return Err(MISSING);
    }
    let draft = entry::draft::<16>()?;
    let mut body = format!(
        r#"<form method="post" action="/owner/sets" hidden id="set" data-csrf="{csrf}" data-set="{draft}">
<fieldset><legend>New set</legend><div class="fields"><label>Name (up to 512 UTF-8 bytes)<input name="name" maxlength="512"></label>
<label>Slot labels (one per line, 1–128 lines, up to 512 UTF-8 bytes each)<textarea name="labels" rows="4"></textarea></label></div>
<button type="button" id="create">Review new set</button>"#
    );
    body.push_str(&controls(&draft));
    let _ = write!(body, "<h2>Saved sets · page {number}</h2>");
    if rows.is_empty() {
        body.push_str("<p>No saved sets yet.</p>");
    } else {
        body.push_str(r#"<ul class="ledger-records" role="list">"#);
        for row in rows.iter().take(set_pages::PAGE_SIZE) {
            let key = u128::from_be_bytes(row.id);
            let _ = write!(
                body,
                r#"<li><a class="purchase-values" href="/owner/sets/{key:032x}">{}</a><p>{} of {} filled</p><p class="bottle-id">Set ID: {key:032x}</p></li>"#,
                text(&row.name),
                row.active_count,
                row.slot_count
            );
        }
        body.push_str("</ul>");
    }
    pager(
        &mut body,
        PATH,
        number,
        rows.len() > set_pages::PAGE_SIZE,
        "sets",
    );
    Ok(Html(document("Collectible sets", &body, desktop)).into_response())
}

struct Detail {
    set: CollectibleSet,
    linked: Vec<LinkedLabel>,
    choices: Vec<BottleLabel>,
}

async fn read(pool: &SqlitePool, id: SetId, number: u32) -> Result<Detail, StatusCode> {
    let mut tx = pool.begin().await.map_err(|_| INTERNAL)?;
    let set = set_read::read(&mut tx, id)
        .await
        .map_err(|_| INTERNAL)?
        .ok_or(MISSING)?;
    let linked = set_bottles::linked_labels(&mut tx, id.0)
        .await
        .map_err(|_| INTERNAL)?;
    let choices = set_bottles::choices(&mut tx, id.0, number)
        .await
        .map_err(|_| INTERNAL)?;
    tx.commit().await.map_err(|_| INTERNAL)?;
    if number > 1 && choices.is_empty() {
        return Err(MISSING);
    }
    Ok(Detail {
        set,
        linked,
        choices,
    })
}

fn bottle_label(b: &BottleLabel) -> String {
    let archived = if b.archived { "Archived · " } else { "" };
    let location = b
        .location
        .as_deref()
        .map(text)
        .unwrap_or_else(|| "No location".into());
    format!("{archived}{} · {location}", text(&b.name))
}

pub(super) async fn detail(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Path(params): Path<Params>,
    headers: HeaderMap,
) -> Reply {
    recheck(&state, &headers)?;
    let key = params.get("id").ok_or(MISSING)?;
    let id = SetId(lower_id(key).map_err(|_| StatusCode::BAD_REQUEST)?);
    let number = page(&params)?;
    let result = read(&pool, id, number).await;
    let (csrf, desktop) = entry::page_session(&state, &headers)?;
    if desktop && number == 1 && matches!(result, Err(MISSING)) {
        return super::flights::missing_readback(id.0, "Set ID", PATH);
    }
    let Detail {
        set,
        linked,
        choices,
    } = result?;
    let mut body = format!(
        r#"<p><a href="/owner/sets">All sets</a></p>
<h2 class="purchase-values">{}</h2><p>{} of {} filled · Revision {}</p>
<p>Archived bottles stay linked but do not count. Changing a link does not edit the bottle.</p>
<form method="post" action="/owner/sets" id="set" data-csrf="{csrf}" data-set="{key}" data-revision="{}">
<fieldset><legend>Choose a slot</legend>"#,
        text(&set.name),
        set.active_count,
        set.slot_count,
        set.revision,
        set.revision
    );
    let shown_choices = choices.iter().take(set_bottles::PAGE_SIZE);
    let ids = BottleIds::new(
        linked
            .iter()
            .map(|row| row.bottle.id)
            .chain(shown_choices.clone().map(|b| b.id)),
    );
    let mut labels = linked.iter();
    for (index, slot) in set.slots.iter().enumerate() {
        let position = slot.position;
        let (current, reference, attrs) = if let Some(bottle) = slot.bottle_id {
            let row = labels.next().ok_or(INTERNAL)?;
            if usize::from(row.position) != position
                || row.bottle.id != bottle.0
                || row.bottle.archived != slot.archived
            {
                return Err(INTERNAL);
            }
            (
                bottle_label(&row.bottle),
                ids.disclosure(bottle.0, Some(index)),
                format!(
                    r#" aria-describedby="bottle-ref-{index}" data-bottle="{:032x}""#,
                    u128::from_be_bytes(bottle.0)
                ),
            )
        } else {
            ("Empty".into(), String::new(), String::new())
        };
        let _ = write!(
            body,
            r#"<div class="bottle-choice"><label class="purchase-values ledger-choice"><input type="radio" name="position" value="{position}" data-linked="{}"{attrs}><span><strong>{position}. {}</strong> <span class="ledger-choice-detail">{current}</span></span></label>{reference}</div>"#,
            slot.bottle_id.is_some(),
            text(&slot.label)
        );
    }
    if labels.next().is_some() {
        return Err(INTERNAL);
    }
    if !linked.is_empty() {
        body.push_str(r#"<button type="button" id="unlink">Review clearing the link</button>"#);
    }
    if choices.is_empty() {
        body.push_str("<p>No other unarchived bottles available.</p>");
    } else {
        let _ = write!(
            body,
            "</fieldset><fieldset><legend>Choose an owned bottle · page {number}</legend>"
        );
        for (offset, b) in shown_choices.enumerate() {
            let index = set.slots.len() + offset;
            let reference = ids.disclosure(b.id, Some(index));
            let _ = write!(
                body,
                r#"<div class="bottle-choice"><label class="purchase-values ledger-choice"><input type="radio" name="bottle" value="{:032x}" data-bottle-revision="{}" data-release-revision="{}" aria-describedby="bottle-ref-{index}"><span>{}</span></label>{reference}</div>"#,
                u128::from_be_bytes(b.id),
                b.bottle_revision,
                b.release_revision,
                bottle_label(b)
            );
        }
        body.push_str(r#"<button type="button" id="link">Review link or replacement</button>"#);
    }
    body.push_str(&controls(key));
    pager(
        &mut body,
        &format!("{PATH}/{key}"),
        number,
        choices.len() > set_bottles::PAGE_SIZE,
        "bottles",
    );
    Ok(Html(document("Collectible set", &body, desktop)).into_response())
}
