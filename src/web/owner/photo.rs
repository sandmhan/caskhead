//! A raw PNG, never a client-supplied filename, URL or multipart envelope.
use super::{Reply, Shared, authorize_read, recheck, target, target_revision, unique};
use crate::web::MediaTransfers as Transfers;
use crate::{
    application::{InventoryError, bottle, bottle_photo, set_bottle_photo},
    media::{MAX_PHOTO_BYTES, PhotoError, PhotoProcessor},
};
use axum::{
    Extension,
    body::{Body, Bytes},
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect},
};
use sqlx::SqlitePool;
use tokio_stream::StreamExt;

pub(super) const PATH: &str = "/owner/photo";
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("photo.js"),
    )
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
    let revision = target_revision(&headers)?;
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
    // Reject logout or expiry during the body read before starting PNG work.
    authorize_read(&state, &headers)?;
    let image = match processor.prepare(bytes).await {
        Ok(image) => image,
        Err(error) => {
            // Session loss takes precedence over a prepare error, without
            // refreshing idle time for a failed preparation.
            authorize_read(&state, &headers)?;
            return Err(match error {
                PhotoError::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
                PhotoError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
                PhotoError::Busy => StatusCode::TOO_MANY_REQUESTS,
                PhotoError::Timeout => StatusCode::REQUEST_TIMEOUT,
                PhotoError::Failed => INTERNAL,
            });
        }
    };
    // A logout during successful preparation also invalidates the write.
    recheck(&state, &headers)?;
    set_bottle_photo(&pool, id, revision, image)
        .await
        .map_err(inventory_status)?;
    Ok(Redirect::to("/owner/collection").into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::owner::{Access, COOKIE, Session};
    use std::{
        future::ready,
        io,
        time::{Duration, Instant},
    };
    use tokio::sync::oneshot;

    // Passes signature preflight, then fails in the blocking decoder.
    const TRUNCATED_PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

    fn signed_in() -> (Shared, HeaderMap, Instant) {
        let last = Instant::now() - Duration::from_secs(1);
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, format!("{COOKIE}=session").parse().unwrap());
        headers.insert("x-caskhead-csrf", "csrf".parse().unwrap());
        headers.insert(
            "x-caskhead-bottle",
            "00000000000000000000000000000001".parse().unwrap(),
        );
        headers.insert("x-caskhead-revision", "1".parse().unwrap());
        let state = Shared::new(std::sync::Mutex::new(Access::Active(Session {
            session: "session".into(),
            csrf: "csrf".into(),
            start: last,
            last,
            filters: Default::default(),
            filter_version: 0,
            preview: None,
        })));
        (state, headers, last)
    }

    async fn send(state: Shared, headers: HeaderMap, body: Body) -> Reply {
        // These requests must never reach SQLite.
        upload(
            State(state),
            Extension(SqlitePool::connect_lazy("sqlite::memory:").unwrap()),
            Extension(Transfers::default()),
            headers,
            body,
        )
        .await
    }

    fn with_worker_held(test: impl AsyncFnOnce(oneshot::Sender<()>)) {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .max_blocking_threads(1)
            .build()
            .unwrap()
            .block_on(async {
                let (release, wait) = oneshot::channel();
                let (started, running) = oneshot::channel();
                let blocker = tokio::task::spawn_blocking(move || {
                    started.send(()).unwrap();
                    // Dropping the sender on panic also frees the thread.
                    let _ = wait.blocking_recv();
                });
                running.await.unwrap();
                test(release).await;
                blocker.await.unwrap();
            });
    }

    #[test]
    fn photo_upload_skips_preparation_after_revocation_during_body() {
        with_worker_held(async |_release| {
            let (state, headers, _) = signed_in();
            let session = state.clone();
            let body = Body::from_stream(tokio_stream::once(()).map(move |()| {
                *session.lock().unwrap() = Access::Closed;
                Ok::<_, io::Error>(Bytes::from_static(TRUNCATED_PNG))
            }));
            let result = tokio::select! {
                biased;
                result = send(state, headers, body) => result,
                () = ready(()) => panic!("revoked upload waited for PNG preparation"),
            };
            assert_eq!(result.err(), Some(StatusCode::UNAUTHORIZED));
        });
    }

    #[test]
    fn photo_upload_hides_prepare_error_after_revocation() {
        with_worker_held(async |release| {
            let (state, headers, _) = signed_in();
            let pending = send(state.clone(), headers, Body::from(TRUNCATED_PNG));
            tokio::pin!(pending);
            tokio::select! {
                biased;
                _ = &mut pending => panic!("PNG preparation finished before worker release"),
                () = ready(()) => (),
            }
            *state.lock().unwrap() = Access::Closed;
            drop(release);
            assert_eq!(pending.await.err(), Some(StatusCode::UNAUTHORIZED));
        });
    }

    #[tokio::test]
    async fn photo_upload_prepare_error_does_not_refresh_idle_time() {
        let (state, headers, last) = signed_in();
        let result = send(state.clone(), headers, Body::from(TRUNCATED_PNG)).await;
        assert_eq!(result.err(), Some(StatusCode::UNPROCESSABLE_ENTITY));
        let access = state.lock().unwrap();
        assert!(matches!(&*access, Access::Active(owner) if owner.last == last));
    }
}
