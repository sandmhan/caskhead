//! Read saved wishes on demand, without putting private selectors in URLs.
use super::{Reply, Shared, authorize_read, entry, recheck, unique};
use crate::{
    application::wish_page,
    domain::{WishId, WishPriority, WishTarget},
};
use axum::{
    Extension,
    extract::State,
    http::{HeaderMap, HeaderName, StatusCode, header},
    response::IntoResponse,
};
use serde_json::json;
use sqlx::SqlitePool;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        concat!(
            include_str!("../price.js"),
            "\n",
            include_str!("wishlist.js")
        ),
    )
}

fn hex(id: [u8; 16]) -> String {
    format!("{:032x}", u128::from_be_bytes(id))
}

pub(super) async fn page(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    authorize_read(&state, &headers)?;
    let key = HeaderName::from_static("x-caskhead-before");
    let before = if headers.contains_key(&key) {
        let raw = unique(&headers, key).ok_or(StatusCode::BAD_REQUEST)?;
        Some(WishId(entry::identifier(raw)?))
    } else {
        None
    };
    let result = wish_page(&pool, before).await;
    recheck(&state, &headers)?;
    let page = result.map_err(entry::save_error)?;
    let mut wishes = Vec::with_capacity(page.wishes.len());
    for row in page.wishes {
        let draft = row.draft;
        let (release, name, brand, revision, retired) = match (draft.target, row.release) {
            (WishTarget::Release(id), Some((name, brand, revision, retired))) => (
                Some(hex(id.0)),
                name,
                brand,
                Some(revision.to_string()),
                retired,
            ),
            (WishTarget::DraftName(name), None) => (None, name, None, None, false),
            _ => return Err(StatusCode::INTERNAL_SERVER_ERROR),
        };
        let priority = match draft.priority {
            WishPriority::Low => "low",
            WishPriority::Normal => "normal",
            WishPriority::High => "high",
        };
        wishes.push(json!({
            "id": hex(row.id.0),
            "name": name,
            "release": release,
            "brand": brand,
            "revision": revision,
            "retired": retired,
            "bottle": row.bottle.map(|id| hex(id.0)),
            "priority": priority,
            "target_minor": draft.target_price.as_ref().map(|price| price.minor.to_string()),
            "currency": draft.target_price.map(|price| price.currency),
            "rarity": draft.rarity,
            "date": draft.date,
            "notes": draft.notes,
            "links": draft.links,
        }));
    }
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        json!({"wishes": wishes, "more": page.more}).to_string(),
    )
        .into_response())
}
