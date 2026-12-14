//! Explicit corrections to one owned bottle, not a pour or a release edit.
use super::{Reply, Shared, entry};
use crate::{
    application::{BottleChange, change_bottle},
    domain::{BottleContents, BottleId, BottleStatus},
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

pub(super) const PATH: &str = "/owner/contents";

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("contents.js"),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Correction {
    csrf: String,
    confirm: bool,
    bottle: String,
    revision: String,
    capacity_ml: u32,
    remaining_ml: u32,
    status: String,
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Correction| &e.csrf)?;
    let invalid = StatusCode::UNPROCESSABLE_ENTITY;
    if !edit.confirm {
        return Err(invalid);
    }
    let status = match edit.status.as_str() {
        "sealed" => BottleStatus::Sealed,
        "opened" => BottleStatus::Opened,
        "finished" => BottleStatus::Finished,
        _ => return Err(invalid),
    };
    let contents =
        BottleContents::new(edit.capacity_ml, edit.remaining_ml, status).map_err(|_| invalid)?;
    change_bottle(
        &pool,
        BottleId(entry::identifier(&edit.bottle)?),
        entry::version(&edit.revision)?,
        BottleChange::Correct(contents),
    )
    .await
    .map_err(entry::save_error)?;
    Ok(Redirect::to("/owner/collection").into_response())
}
