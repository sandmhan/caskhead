//! A raw PNG, never a client-supplied filename, URL or multipart envelope.
use super::{Reply, Shared, authenticate, entry, unique};
use crate::{
    application::{InventoryError, bottle, bottle_photo, set_bottle_photo},
    domain::BottleId,
    media::{MAX_PHOTO_BYTES, PhotoError, PhotoProcessor},
};
use axum::{
    Extension,
    body::{Body, Bytes},
    extract::State,
    http::{HeaderMap, HeaderName, StatusCode, header},
    response::{IntoResponse, Redirect},
};
use constant_time_eq::constant_time_eq;
use sqlx::SqlitePool;
use std::{sync::Arc, time::Instant};
use tokio_stream::StreamExt;

pub(super) const PATH: &str = "/owner/photo";
pub(super) type Transfers = Arc<tokio::sync::Mutex<PhotoProcessor>>;
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("photo.js"),
    )
}

fn target(state: &Shared, headers: &HeaderMap) -> Result<BottleId, StatusCode> {
    let field = |name| unique(headers, HeaderName::from_static(name));
    {
        let mut access = state.lock().map_err(|_| INTERNAL)?;
        let owner = authenticate(&mut access, headers, Instant::now())?;
        let csrf = field("x-caskhead-csrf").ok_or(StatusCode::FORBIDDEN)?;
        if !constant_time_eq(csrf.as_bytes(), owner.csrf.as_bytes()) {
            return Err(StatusCode::FORBIDDEN);
        }
    }
    entry::identifier(field("x-caskhead-bottle").ok_or(StatusCode::BAD_REQUEST)?).map(BottleId)
}

fn recheck(state: &Shared, headers: &HeaderMap) -> Result<(), StatusCode> {
    let mut access = state.lock().map_err(|_| INTERNAL)?;
    let now = Instant::now();
    authenticate(&mut access, headers, now)?.last = now;
    Ok(())
}

fn inventory_status(error: InventoryError) -> StatusCode {
    match error {
        InventoryError::Missing => StatusCode::NOT_FOUND,
        InventoryError::Conflict | InventoryError::Archived => StatusCode::CONFLICT,
        _ => INTERNAL,
    }
}

// Keep the transfer slot with the bytes until Hyper sends or drops them.
struct Download {
    bytes: Vec<u8>,
    _slot: tokio::sync::OwnedMutexGuard<PhotoProcessor>,
}

impl AsRef<[u8]> for Download {
    fn as_ref(&self) -> &[u8] {
        &self.bytes
    }
}

pub(super) async fn current(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Extension(transfers): Extension<Transfers>,
    headers: HeaderMap,
) -> Reply {
    let id = target(&state, &headers)?;
    let slot = transfers
        .try_lock_owned()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    // Resolve the exact revision observed here, even if another writer edits
    // the bottle before the file read. Never substitute another version.
    let result = async {
        let revision = bottle(&pool, id).await?.revision;
        let image = bottle_photo(&pool, id, revision).await?;
        Ok((revision, image))
    }
    .await;
    recheck(&state, &headers)?;
    let (revision, image) = result.map_err(inventory_status)?;
    let version = [("x-caskhead-revision", revision.to_string())];
    let Some(bytes) = image else {
        return Ok((StatusCode::NO_CONTENT, version).into_response());
    };
    let png = Bytes::from_owner(Download { bytes, _slot: slot });
    Ok((version, [(header::CONTENT_TYPE, "image/png")], png).into_response())
}

pub(super) async fn upload(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Extension(transfers): Extension<Transfers>,
    headers: HeaderMap,
    body: Body,
) -> Reply {
    let id = target(&state, &headers)?;
    let revision = entry::version(
        unique(&headers, HeaderName::from_static("x-caskhead-revision"))
            .ok_or(StatusCode::BAD_REQUEST)?,
    )?;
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
    let processor = transfers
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
    recheck(&state, &headers)?;
    set_bottle_photo(&pool, id, revision, image)
        .await
        .map_err(inventory_status)?;
    Ok(Redirect::to("/owner/collection").into_response())
}
