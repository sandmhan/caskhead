//! A raw PNG, never a client-supplied filename, URL or multipart envelope.
use super::{Reply, Shared, authenticate, entry, unique};
use crate::{
    application::{InventoryError, set_bottle_photo},
    domain::BottleId,
    media::{MAX_PHOTO_BYTES, PhotoError, PhotoProcessor},
};
use axum::{
    Extension,
    body::Body,
    extract::State,
    http::{HeaderMap, HeaderName, StatusCode, header},
    response::{IntoResponse, Redirect},
};
use constant_time_eq::constant_time_eq;
use sqlx::SqlitePool;
use std::{sync::Arc, time::Instant};
use tokio_stream::StreamExt;

pub(super) const PATH: &str = "/owner/photo";
pub(super) type Uploads = Arc<tokio::sync::Mutex<PhotoProcessor>>;
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

pub(super) async fn upload(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Extension(uploads): Extension<Uploads>,
    headers: HeaderMap,
    body: Body,
) -> Reply {
    let field = |name| unique(&headers, HeaderName::from_static(name));
    {
        let mut access = state.lock().map_err(|_| INTERNAL)?;
        let owner = authenticate(&mut access, &headers, Instant::now())?;
        let csrf = field("x-caskhead-csrf").ok_or(StatusCode::FORBIDDEN)?;
        if !constant_time_eq(csrf.as_bytes(), owner.csrf.as_bytes()) {
            return Err(StatusCode::FORBIDDEN);
        }
    }
    let id = BottleId(entry::identifier(
        field("x-caskhead-bottle").ok_or(StatusCode::BAD_REQUEST)?,
    )?);
    let revision = entry::version(field("x-caskhead-revision").ok_or(StatusCode::BAD_REQUEST)?)?;
    if headers.contains_key(header::CONTENT_ENCODING) {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    if unique(&headers, header::CONTENT_LENGTH)
        .and_then(|n| n.parse::<u64>().ok())
        .is_some_and(|n| n > MAX_PHOTO_BYTES as u64)
    {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }

    // Reserve before polling the body, not just before decoding. Copy into
    // one bounded buffer rather than retaining every tiny HTTP chunk.
    let processor = uploads
        .try_lock()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let mut chunks = body.into_data_stream();
    let mut bytes = Vec::with_capacity(MAX_PHOTO_BYTES);
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|_| StatusCode::BAD_REQUEST)?;
        if chunk.len() > MAX_PHOTO_BYTES - bytes.len() {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        bytes.extend_from_slice(&chunk);
    }
    let image = processor
        .prepare(bytes)
        .await
        .map_err(|error| match error {
            PhotoError::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
            PhotoError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            PhotoError::Busy => StatusCode::TOO_MANY_REQUESTS,
            PhotoError::Timeout => StatusCode::REQUEST_TIMEOUT,
            PhotoError::Failed => INTERNAL,
        })?;
    // A logout during transfer or processing invalidates the pending upload.
    {
        let mut access = state.lock().map_err(|_| INTERNAL)?;
        let now = Instant::now();
        authenticate(&mut access, &headers, now)?.last = now;
    }
    set_bottle_photo(&pool, id, revision, image)
        .await
        .map_err(|error| match error {
            InventoryError::Missing => StatusCode::NOT_FOUND,
            InventoryError::Conflict | InventoryError::Archived => StatusCode::CONFLICT,
            _ => INTERNAL,
        })?;
    Ok(Redirect::to("/owner/collection").into_response())
}
