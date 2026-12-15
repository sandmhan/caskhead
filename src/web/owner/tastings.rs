//! Read one page of private notes for the selected physical bottle.
use super::{Reply, Shared, entry, recheck, target, target_revision, unique};
use crate::{application::tasting_history, domain::TastingId};
use axum::{
    Extension,
    extract::State,
    http::{HeaderMap, HeaderName, StatusCode, header},
    response::IntoResponse,
};
use serde_json::json;
use sqlx::SqlitePool;

pub(super) const PATH: &str = "/owner/tastings";

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("tasting-history.js"),
    )
}

pub(super) async fn page(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    let bottle = target(&state, &headers)?;
    let revision = target_revision(&headers)?;
    let before = HeaderName::from_static("x-caskhead-before");
    let cursor = if headers.contains_key(&before) {
        let raw = unique(&headers, before).ok_or(StatusCode::BAD_REQUEST)?;
        Some(TastingId(entry::identifier(raw)?))
    } else {
        None
    };
    let result = tasting_history(&pool, bottle, revision, cursor).await;
    recheck(&state, &headers)?;
    let page = result.map_err(entry::save_error)?;
    let notes: Vec<_> = page
        .notes
        .iter()
        .map(|(id, note)| {
            let draft = note.details();
            json!({
                "id": format!("{:032x}", u128::from_be_bytes(id.0)),
                "date": draft.date,
                "rating": draft.rating.map(|rating| rating.to_string()),
                "nose": draft.nose,
                "palate": draft.palate,
                "finish": draft.finish,
                "notes": draft.notes,
                "tags": draft.tags,
            })
        })
        .collect();
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        json!({"notes": notes, "more": page.more}).to_string(),
    )
        .into_response())
}
