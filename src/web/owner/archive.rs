//! Explicit, revision-checked operations, never a toggle on the latest state.
use super::{Reply, Shared, entry};
use crate::{
    application::{BottleChange, change_bottle},
    domain::BottleId,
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

pub(super) const PATH: &str = "/owner/archive";

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("archive.js"),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirmation {
    csrf: String,
    confirm: bool,
    bottle: String,
    revision: String,
    action: String,
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Confirmation| &e.csrf)?;
    if !edit.confirm {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let change = match edit.action.as_str() {
        "archive" => BottleChange::Archive,
        "restore" => BottleChange::Restore,
        _ => return Err(StatusCode::BAD_REQUEST),
    };
    change_bottle(
        &pool,
        BottleId(entry::identifier(&edit.bottle)?),
        entry::version(&edit.revision)?,
        change,
    )
    .await
    .map_err(entry::save_error)?;
    Ok(Redirect::to("/owner/collection").into_response())
}
