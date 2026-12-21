//! Read the authorized phone scan body without interpreting its image bytes.

use crate::media::MAX_PHOTO_BYTES;
use axum::{
    body::Body,
    http::{HeaderMap, StatusCode, header},
};
use std::time::Duration;
use tokio::time::{Instant, timeout_at};
use tokio_stream::StreamExt;

const READ_BUDGET: Duration = Duration::from_secs(15);

/// Collect a raw upload only after the caller checks authorization and reserves
/// a transfer slot. The caller rechecks authorization before using the bytes.
pub(in crate::web) async fn read(headers: &HeaderMap, body: Body) -> Result<Vec<u8>, StatusCode> {
    read_until(headers, body, Instant::now() + READ_BUDGET).await
}

fn content_length(headers: &HeaderMap) -> Result<Option<usize>, StatusCode> {
    let mut fields = headers.get_all(header::CONTENT_LENGTH).iter();
    let Some(field) = fields.next() else {
        return Ok(None);
    };
    if fields.next().is_some() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let value = field.to_str().map_err(|_| StatusCode::BAD_REQUEST)?;
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    // With only decimal digits remaining, parse failure means overflow.
    let length = value
        .parse::<usize>()
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    if length > MAX_PHOTO_BYTES {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    Ok(Some(length))
}

async fn read_until(
    headers: &HeaderMap,
    body: Body,
    deadline: Instant,
) -> Result<Vec<u8>, StatusCode> {
    let declared = content_length(headers)?;
    timeout_at(deadline, async {
        let mut chunks = body.into_data_stream();
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(declared.unwrap_or(MAX_PHOTO_BYTES))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        loop {
            let next = chunks.next().await;
            // A ready body can make progress without yielding to the timer.
            if Instant::now() >= deadline {
                return Err(StatusCode::REQUEST_TIMEOUT);
            }
            let Some(chunk) = next else { break };
            let chunk = chunk.map_err(|_| StatusCode::BAD_REQUEST)?;
            if chunk.len() > MAX_PHOTO_BYTES - bytes.len() {
                return Err(StatusCode::PAYLOAD_TOO_LARGE);
            }
            if declared.is_some_and(|length| chunk.len() > length - bytes.len()) {
                return Err(StatusCode::BAD_REQUEST);
            }
            bytes.extend_from_slice(&chunk);
        }
        if declared.is_some_and(|length| length != bytes.len()) {
            return Err(StatusCode::BAD_REQUEST);
        }
        Ok(bytes)
    })
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Bytes, http::HeaderValue};
    use std::io;

    fn with_length(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_LENGTH, value.parse().unwrap());
        headers
    }

    fn unread_body() -> Body {
        Body::from_stream(
            tokio_stream::once(()).map(|()| -> Result<Bytes, io::Error> {
                panic!("invalid Content-Length must be rejected before polling the body")
            }),
        )
    }

    #[tokio::test]
    async fn rejects_bad_and_oversized_lengths_before_polling() {
        for invalid in ["", " 1", "1 ", "+1", "-1", "1, 1", "1x"] {
            assert_eq!(
                read(&with_length(invalid), unread_body()).await,
                Err(StatusCode::BAD_REQUEST),
                "{invalid:?}"
            );
        }
        let mut opaque = HeaderMap::new();
        opaque.insert(
            header::CONTENT_LENGTH,
            HeaderValue::from_bytes(b"\xff").unwrap(),
        );
        assert_eq!(
            read(&opaque, unread_body()).await,
            Err(StatusCode::BAD_REQUEST)
        );

        let mut repeated = with_length("1");
        repeated.append(header::CONTENT_LENGTH, HeaderValue::from_static("1"));
        assert_eq!(
            read(&repeated, unread_body()).await,
            Err(StatusCode::BAD_REQUEST)
        );
        for oversized in [(MAX_PHOTO_BYTES + 1).to_string(), "9".repeat(40)] {
            assert_eq!(
                read(&with_length(&oversized), unread_body()).await,
                Err(StatusCode::PAYLOAD_TOO_LARGE)
            );
        }
    }

    fn limit_stream() -> impl tokio_stream::Stream<Item = Result<Bytes, io::Error>> {
        static CHUNK: [u8; 64 * 1024] = [0xa5; 64 * 1024];
        tokio_stream::iter((0..MAX_PHOTO_BYTES).step_by(CHUNK.len()).map(|offset| {
            let count = (MAX_PHOTO_BYTES - offset).min(CHUNK.len());
            Ok(Bytes::from_static(&CHUNK[..count]))
        }))
    }

    #[tokio::test]
    async fn accepts_the_cap_and_rejects_the_next_byte_with_or_without_length() {
        for headers in [HeaderMap::new(), with_length(&MAX_PHOTO_BYTES.to_string())] {
            let body = read(&headers, Body::from_stream(limit_stream()))
                .await
                .unwrap();
            assert_eq!(body.len(), MAX_PHOTO_BYTES);
            assert!(body.iter().all(|&byte| byte == 0xa5));
            drop(body);

            let overflow = limit_stream().chain(tokio_stream::once(Ok(Bytes::from_static(b"!"))));
            assert_eq!(
                read(&headers, Body::from_stream(overflow)).await,
                Err(StatusCode::PAYLOAD_TOO_LARGE)
            );
        }
    }

    #[tokio::test]
    async fn collects_in_order_and_requires_clean_eof_at_the_declared_length() {
        let chunks = || Body::from_stream(tokio_stream::iter([Ok::<_, io::Error>("a"), Ok("bc")]));
        assert_eq!(read(&with_length("003"), chunks()).await.unwrap(), b"abc");
        assert_eq!(read(&HeaderMap::new(), chunks()).await.unwrap(), b"abc");
        for length in ["0", "2", "4"] {
            assert_eq!(
                read(&with_length(length), chunks()).await,
                Err(StatusCode::BAD_REQUEST)
            );
        }
        assert!(
            read(&with_length("0"), Body::empty())
                .await
                .unwrap()
                .is_empty()
        );

        let broken = Body::from_stream(tokio_stream::iter([
            Ok("a"),
            Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
        ]));
        assert_eq!(
            read(&with_length("1"), broken).await,
            Err(StatusCode::BAD_REQUEST)
        );
    }

    #[tokio::test]
    async fn an_expired_deadline_rejects_stalled_and_ready_bodies_without_waiting() {
        let deadline = Instant::now() - Duration::from_secs(1);
        let stalled = Body::from_stream(tokio_stream::pending::<Result<&str, io::Error>>());
        let ready = Body::from_stream(tokio_stream::once(Ok::<_, io::Error>("a")));
        for body in [stalled, ready] {
            assert_eq!(
                read_until(&with_length("1"), body, deadline).await,
                Err(StatusCode::REQUEST_TIMEOUT)
            );
        }
    }
}
