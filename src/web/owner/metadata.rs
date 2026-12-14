//! Replace a purchase's tags and typed fields as one reviewed set.
use super::{Reply, Shared, entry, recheck, target, target_revision};
use crate::{
    application::{BottleChange, change_bottle, editable_metadata},
    domain::{BottleId, BottleMetadata, FieldValue},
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

pub(super) const PATH: &str = "/owner/metadata";
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("metadata.js"),
    )
}

pub(super) async fn current(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    let id = target(&state, &headers)?;
    let revision = target_revision(&headers)?;
    let result = editable_metadata(&pool, id, revision).await;
    recheck(&state, &headers)?;
    let data = result.map_err(entry::save_error)?;
    let tags: Vec<_> = data.tags().collect();
    let fields: Vec<_> = data
        .fields()
        .iter()
        .map(|(name, value)| {
            let (kind, raw) = match value {
                FieldValue::Text(text) => ("text", text.clone()),
                FieldValue::Integer(n) => ("integer", n.to_string()),
                FieldValue::Flag(flag) => ("flag", flag.to_string()),
            };
            (name, kind, raw)
        })
        .collect();
    let json = serde_json::json!({"tags": tags, "fields": fields});
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        json.to_string(),
    )
        .into_response())
}

// Both lists are required even on clear. Preserve duplicate names for domain
// validation, and never let JavaScript round a signed 64-bit integer.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    csrf: String,
    confirm: bool,
    bottle: String,
    revision: String,
    tags: Vec<String>,
    fields: Vec<(String, String, String)>,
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
    let mut fields = Vec::with_capacity(edit.fields.len());
    for (name, kind, raw) in edit.fields {
        let value = match kind.as_str() {
            "text" => FieldValue::Text(raw),
            "integer" => {
                let n = raw.parse::<i64>().map_err(|_| INVALID)?;
                if n.to_string() != raw {
                    return Err(INVALID);
                }
                FieldValue::Integer(n)
            }
            "flag" => FieldValue::Flag(raw.parse().map_err(|_| INVALID)?),
            _ => return Err(INVALID),
        };
        fields.push((name, value));
    }
    let data = BottleMetadata::new(edit.tags, fields).map_err(|_| INVALID)?;
    change_bottle(
        &pool,
        BottleId(entry::identifier(&edit.bottle)?),
        entry::version(&edit.revision)?,
        BottleChange::Metadata(data),
    )
    .await
    .map_err(entry::save_error)?;
    Ok(Redirect::to("/owner/collection").into_response())
}
