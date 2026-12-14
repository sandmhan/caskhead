//! Review one shared catalog entry, including purchases outside the current filters.
use super::{Reply, Shared, entry, recheck, selector, target_revision};
use crate::{
    application::{ReleaseChange, change_shared_release, shared_release},
    domain::{Release, ReleaseDetails, ReleaseId},
};
use axum::{
    Extension,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect},
};
use serde::Deserialize;
use sqlx::SqlitePool;

pub(super) const PATH: &str = "/owner/release";
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("release.js"),
    )
}

async fn snapshot(
    state: &Shared,
    pool: &SqlitePool,
    headers: &HeaderMap,
) -> Result<(Release, i64), StatusCode> {
    let id = ReleaseId(selector(state, headers, "x-caskhead-release")?);
    let result = shared_release(pool, id, target_revision(headers)?).await;
    recheck(state, headers)?;
    result.map_err(entry::save_error)
}

pub(super) async fn current(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    let (release, purchases) = snapshot(&state, &pool, &headers).await?;
    if release.archived {
        return Err(StatusCode::CONFLICT);
    }
    let details = release.details;
    let number = |value: Option<u16>| value.map(|n| n.to_string()).unwrap_or_default();
    let json = serde_json::json!({
        "purchases": purchases.to_string(),
        "name": details.name,
        "brand": details.brand.unwrap_or_default(),
        "kind": details.kind.unwrap_or_default(),
        "age_years": number(details.age_years),
        "abv_bp": number(details.abv_bp),
        "batch": details.batch.unwrap_or_default(),
        "release_year": number(details.release_year),
        "mash_bill": details.mash_bill.unwrap_or_default(),
        "cask": details.cask.unwrap_or_default(),
        "notes": details.notes.unwrap_or_default(),
    });
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        json.to_string(),
    )
        .into_response())
}

// Require all editable fields. Only an explicit empty string clears a value.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    csrf: String,
    confirm: bool,
    release: String,
    revision: String,
    purchases: String,
    name: String,
    brand: String,
    kind: String,
    age_years: String,
    abv_bp: String,
    batch: String,
    release_year: String,
    mash_bill: String,
    cask: String,
    notes: String,
}

fn number(text: &str) -> Result<Option<u16>, StatusCode> {
    if text.is_empty() {
        return Ok(None);
    }
    let value = text.parse::<u16>().map_err(|_| INVALID)?;
    if value.to_string() != text {
        return Err(INVALID);
    }
    Ok(Some(value))
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Edit| &e.csrf)?;
    if !edit.confirm {
        return Err(INVALID);
    }
    let optional = |s: String| (!s.is_empty()).then_some(s);
    let details = ReleaseDetails {
        name: edit.name,
        distillery_id: None, // The application retains the current link.
        brand: optional(edit.brand),
        kind: optional(edit.kind),
        age_years: number(&edit.age_years)?,
        abv_bp: number(&edit.abv_bp)?,
        batch: optional(edit.batch),
        release_year: number(&edit.release_year)?,
        mash_bill: optional(edit.mash_bill),
        cask: optional(edit.cask),
        notes: optional(edit.notes),
    };
    change_shared_release(
        &pool,
        ReleaseId(entry::identifier(&edit.release)?),
        entry::version(&edit.revision)?,
        entry::version(&edit.purchases)?,
        ReleaseChange::Edit(&details),
    )
    .await
    .map_err(entry::save_error)?;
    Ok(Redirect::to("/owner/collection").into_response())
}

pub(super) const RETIREMENT: &str = "/owner/retirement";

pub(super) async fn retirement_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("retirement.js"),
    )
}

pub(super) async fn impact(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    let (release, purchases) = snapshot(&state, &pool, &headers).await?;
    let json = serde_json::json!({"retired":release.archived,"purchases":purchases.to_string()});
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        json.to_string(),
    )
        .into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Retirement {
    csrf: String,
    confirm: bool,
    release: String,
    revision: String,
    purchases: String,
    action: String,
}

pub(super) async fn retirement(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let request = entry::owner_json(&state, &headers, &body, |r: &Retirement| &r.csrf)?;
    if !request.confirm {
        return Err(INVALID);
    }
    let change = match request.action.as_str() {
        "retire" => ReleaseChange::Archive,
        "restore" => ReleaseChange::Restore,
        _ => return Err(INVALID),
    };
    change_shared_release(
        &pool,
        ReleaseId(entry::identifier(&request.release)?),
        entry::version(&request.revision)?,
        entry::version(&request.purchases)?,
        change,
    )
    .await
    .map_err(entry::save_error)?;
    Ok(Redirect::to("/owner/collection").into_response())
}
