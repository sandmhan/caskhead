//! Owner-only creation of a new release and its first sealed bottle.
use super::{Reply, Shared, authenticate};
use crate::{
    application::{InventoryError, create_release_with_bottle},
    domain::{Acquisition, BottleContents, BottleId, BottleStatus, ReleaseDetails, ReleaseId},
};
use axum::{
    Extension,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Redirect},
};
use constant_time_eq::constant_time_eq;
use serde::Deserialize;
use sqlx::SqlitePool;
use std::time::Instant;

pub(super) const PATH: &str = "/owner/new";
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("entry.js"),
    )
}

// Two UUIDv4 values per page, not per POST. The primary keys enforce at-most-once
// creation across concurrent submissions and restarts without a draft store.
fn draft() -> Result<String, StatusCode> {
    let mut ids = [0; 32];
    getrandom::fill(&mut ids).map_err(|_| INTERNAL)?;
    for id in ids.as_chunks_mut::<16>().0 {
        id[6] = (id[6] & 0x0f) | 0x40;
        id[8] = (id[8] & 0x3f) | 0x80;
    }
    Ok(ids.iter().map(|b| format!("{b:02x}")).collect())
}

fn uuid(hex: &str) -> Result<[u8; 16], StatusCode> {
    let mut id = [0; 16];
    for (i, byte) in id.iter_mut().enumerate() {
        let pair = hex.get(i * 2..i * 2 + 2).ok_or(INVALID)?;
        *byte = u8::from_str_radix(pair, 16).map_err(|_| INVALID)?;
    }
    if id[6] >> 4 != 4 || id[8] >> 6 != 2 {
        return Err(INVALID);
    }
    Ok(id)
}

pub(super) async fn form(State(state): State<Shared>, headers: HeaderMap) -> Reply {
    let mut access = state.lock().map_err(|_| INTERNAL)?;
    let now = Instant::now();
    let owner = authenticate(&mut access, &headers, now)?;
    owner.last = now;
    Ok(Html(
        include_str!("entry.html")
            .replace("{csrf}", &owner.csrf)
            .replace("{draft}", &draft()?),
    )
    .into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    csrf: String,
    draft: String,
    confirm: bool,
    name: String,
    brand: String,
    capacity_ml: u32,
    location: String,
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let entry = {
        let mut access = state.lock().map_err(|_| INTERNAL)?;
        let now = Instant::now();
        let owner = authenticate(&mut access, &headers, now)?;
        // Serde also accepts positional arrays for structs. Require named fields.
        if !body.trim_ascii_start().starts_with(b"{") {
            return Err(StatusCode::BAD_REQUEST);
        }
        let entry: Entry = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
        if !constant_time_eq(entry.csrf.as_bytes(), owner.csrf.as_bytes()) {
            return Err(StatusCode::FORBIDDEN);
        }
        owner.last = now;
        entry
    };
    if !entry.confirm
        || entry.draft.len() != 64
        || !entry.draft.bytes().all(|b| b.is_ascii_hexdigit())
        || [&entry.name, &entry.brand, &entry.location]
            .iter()
            .any(|s| s.contains(['\r', '\n']))
    {
        return Err(INVALID);
    }
    let release = ReleaseId(uuid(&entry.draft[..32])?);
    let bottle = BottleId(uuid(&entry.draft[32..])?);
    let details = ReleaseDetails {
        name: entry.name,
        brand: (!entry.brand.is_empty()).then_some(entry.brand),
        ..Default::default()
    };
    let acquisition = Acquisition {
        location: (!entry.location.is_empty()).then_some(entry.location),
        ..Default::default()
    };
    let contents = BottleContents::new(entry.capacity_ml, entry.capacity_ml, BottleStatus::Sealed)
        .map_err(|_| INVALID)?;
    create_release_with_bottle(&pool, release, &details, bottle, contents, acquisition)
        .await
        .map_err(|error| match error {
            InventoryError::Conflict => StatusCode::CONFLICT,
            InventoryError::Invalid(_) | InventoryError::Contents(_) => INVALID,
            _ => INTERNAL,
        })?;
    Ok(Redirect::to("/owner/collection").into_response())
}
