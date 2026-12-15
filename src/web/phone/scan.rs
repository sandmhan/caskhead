//! Decode a raw PNG for a paired phone without looking up or saving anything.

use super::{Phone, check_post, protect, refusal};
use crate::{
    application::phone_credentials::PhoneSessions,
    domain::Symbology,
    media::{PhotoError, PhotoProcessor},
};
use axum::{
    Extension,
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::{Mutex, MutexGuard};

#[derive(Serialize)]
struct ScanCode<'a> {
    format: &'static str,
    digits: &'a str,
    gtin14: &'a str,
}

/// Serve `POST /scan/png` only on the opt-in phone entry router.
pub(super) async fn scan_png(
    State(phone): State<Phone>,
    Extension(processor): Extension<Arc<Mutex<PhotoProcessor>>>,
    request: Request,
) -> Response {
    scan(&phone, &processor, request)
        .await
        .unwrap_or_else(refusal)
}

async fn scan(
    phone: &Phone,
    processor: &Mutex<PhotoProcessor>,
    request: Request,
) -> Result<Response, StatusCode> {
    let (parts, body) = request.into_parts();
    check_post(phone, &parts, "image/png")?;
    let sessions = authorize(phone, &parts.headers).await?;
    // Reserve transfer capacity before polling a single byte. Do not block
    // revocation or replacement pairing while a client is uploading.
    let processor = processor
        .try_lock()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    drop(sessions);
    let body = super::upload::read(&parts.headers, body).await;

    // Revocation during an upload prevents decoding or returning a body error.
    // Drop the session lock before waiting on the worker, too.
    drop(authorize(phone, &parts.headers).await?);
    let result = processor.scan_png(body?).await;
    // Suppress the result if revocation or replacement won during decoding.
    let _sessions = authorize(phone, &parts.headers).await?;
    let Some(barcode) = result.map_err(decode_status)? else {
        return Ok(refusal(StatusCode::NO_CONTENT));
    };
    let format = match barcode.symbology() {
        Symbology::UpcA => "UPC_A",
        Symbology::UpcE => "UPC_E",
        Symbology::Ean8 => "EAN_8",
        Symbology::Ean13 => "EAN_13",
    };
    let json = serde_json::to_vec(&ScanCode {
        format,
        digits: barcode.original(),
        gtin14: barcode.gtin14(),
    })
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(protect(
        ([(header::CONTENT_TYPE, "application/json")], json).into_response(),
    ))
}

pub(super) async fn authorize<'a>(
    phone: &'a Phone,
    headers: &HeaderMap,
) -> Result<MutexGuard<'a, PhoneSessions>, StatusCode> {
    let mut sessions = phone.sessions.lock().await;
    if phone.address.authorize_entry_write(headers, &mut sessions) {
        Ok(sessions)
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

pub(super) fn decode_status(error: PhotoError) -> StatusCode {
    match error {
        PhotoError::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
        PhotoError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        PhotoError::Busy => StatusCode::TOO_MANY_REQUESTS,
        PhotoError::Timeout => StatusCode::REQUEST_TIMEOUT,
        PhotoError::Failed => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

#[cfg(test)]
mod tests {
    use super::scan_png;
    use crate::{
        media::{MAX_PHOTO_BYTES, PhotoError, PhotoProcessor},
        web::phone::Phone,
    };
    use axum::{
        Extension,
        body::{Body, Bytes, to_bytes},
        extract::{ConnectInfo, Request, State},
        http::{HeaderValue, StatusCode, header},
        response::Response,
    };
    use serde_json::{Value, json};
    use std::{future::ready, io, iter, net::SocketAddr, sync::Arc};
    use tokio::sync::{Mutex, mpsc};
    use tokio_stream::wrappers::ReceiverStream;

    struct Paired {
        phone: Phone,
        processor: Arc<Mutex<PhotoProcessor>>,
        peer: SocketAddr,
        cookie: String,
        csrf: String,
    }

    impl Paired {
        fn new() -> Self {
            let address = crate::web::lan_address::LanAddress::parse("192.168.1.10", 8080).unwrap();
            let peer: SocketAddr = "192.168.1.20:12345".parse().unwrap();
            let mut sessions = crate::application::phone_credentials::PhoneSessions::default();
            let pin = sessions.challenge().unwrap();
            let credentials = sessions.redeem(peer.ip(), pin.digits()).unwrap();
            let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
            Self {
                phone: Phone {
                    address,
                    sessions: Arc::new(Mutex::new(sessions)),
                },
                processor: Arc::default(),
                peer,
                cookie: format!("caskhead_phone={}", hex(credentials.token())),
                csrf: hex(credentials.csrf()),
            }
        }

        fn request(&self, body: Body) -> Request {
            Request::post("/scan/png")
                .header(header::HOST, self.phone.address.host())
                .header(header::ORIGIN, self.phone.address.origin())
                .header(header::CONTENT_TYPE, "image/png")
                .header(header::COOKIE, self.cookie.as_str())
                .header("x-caskhead-csrf", self.csrf.as_str())
                .extension(ConnectInfo(self.peer))
                .body(body)
                .unwrap()
        }

        async fn send(&self, request: Request) -> Response {
            scan_png(
                State(self.phone.clone()),
                Extension(self.processor.clone()),
                request,
            )
            .await
        }
    }

    fn unpollable_body() -> Body {
        Body::from_stream(tokio_stream::iter(iter::from_fn(
            || -> Option<Result<Bytes, io::Error>> {
                panic!("rejected upload body was polled");
            },
        )))
    }

    fn protected(response: &Response) {
        let headers = response.headers();
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert!(headers.contains_key(header::CONTENT_SECURITY_POLICY));
        assert!(!headers.contains_key(header::SET_COOKIE));
        assert!(
            !headers
                .keys()
                .any(|name| name.as_str().starts_with("access-control-"))
        );
    }

    async fn empty(response: Response, status: StatusCode) {
        assert_eq!(response.status(), status);
        protected(&response);
        assert!(to_bytes(response.into_body(), 0).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn denies_before_polling_the_body() {
        let f = Paired::new();
        for name in [
            header::ORIGIN,
            header::COOKIE,
            "x-caskhead-csrf".parse().unwrap(),
        ] {
            let mut request = f.request(unpollable_body());
            request.headers_mut().remove(name);
            empty(f.send(request).await, StatusCode::FORBIDDEN).await;
        }
        let mut request = f.request(unpollable_body());
        request
            .headers_mut()
            .append("x-caskhead-csrf", HeaderValue::from_str(&f.csrf).unwrap());
        empty(f.send(request).await, StatusCode::FORBIDDEN).await;

        f.phone.sessions.lock().await.revoke();
        empty(
            f.send(f.request(unpollable_body())).await,
            StatusCode::FORBIDDEN,
        )
        .await;
    }

    #[tokio::test]
    async fn busy_does_not_poll_the_body_or_override_denial() {
        let f = Paired::new();
        let _slot = f.processor.try_lock().unwrap();
        let valid = f.request(unpollable_body());
        let mut denied = f.request(unpollable_body());
        denied.headers_mut().remove(header::COOKIE);
        for (request, status) in [
            (valid, StatusCode::TOO_MANY_REQUESTS),
            (denied, StatusCode::FORBIDDEN),
        ] {
            let response = tokio::select! {
                biased;
                response = f.send(request) => response,
                () = ready(()) => panic!("request waited for a busy transfer slot"),
            };
            empty(response, status).await;
        }
    }

    // Occupy the only blocking thread so that a submitted decode cannot finish
    // until the test explicitly releases it. Dropping the sender on panic also
    // unblocks the thread, allowing the runtime to shut down.
    fn with_worker_held(test: impl AsyncFnOnce(tokio::sync::oneshot::Sender<()>)) {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .max_blocking_threads(1)
            .build()
            .unwrap()
            .block_on(async {
                let (release, wait) = tokio::sync::oneshot::channel();
                let (started, running) = tokio::sync::oneshot::channel();
                let blocker = tokio::task::spawn_blocking(move || {
                    started.send(()).unwrap();
                    let _ = wait.blocking_recv();
                });
                running.await.unwrap();
                test(release).await;
                blocker.await.unwrap();
            });
    }

    #[test]
    fn revocation_while_waiting_for_the_body_discards_the_upload() {
        with_worker_held(async |_release| {
            let f = Paired::new();
            let (tx, rx) = mpsc::channel(1);
            let body = Body::from_stream(ReceiverStream::<Result<Bytes, io::Error>>::new(rx));
            let pending = f.send(f.request(body));
            tokio::pin!(pending);
            tokio::select! {
                biased;
                response = &mut pending => panic!("unexpected early response: {}", response.status()),
                () = ready(()) => (),
            }
            assert!(
                f.processor.try_lock().is_err(),
                "did not reserve a slot before the body"
            );
            f.phone
                .sessions
                .try_lock()
                .expect("session lock held during upload")
                .revoke();
            tx.try_send(Ok(Bytes::from(barcode_png()))).unwrap();
            drop(tx);
            // The entire valid body is ready. Calling scan_png would now block
            // on the held worker, even if a later check would also return 403.
            let response = tokio::select! {
                biased;
                response = &mut pending => response,
                () = ready(()) => panic!("revoked upload waited for decoding"),
            };
            empty(response, StatusCode::FORBIDDEN).await;
            assert!(
                f.processor.try_lock().is_ok(),
                "transfer slot was not released"
            );
        });
    }

    #[test]
    fn revocation_during_decode_suppresses_the_barcode() {
        with_worker_held(async |release| {
            let f = Paired::new();
            let processor = f.processor.try_lock().unwrap().clone();
            let image = barcode_png();
            let pending = f.send(f.request(Body::from(image.clone())));
            tokio::pin!(pending);
            tokio::select! {
                biased;
                response = &mut pending => panic!("unexpected early response: {}", response.status()),
                () = ready(()) => (),
            }
            // The shared permit proves the first decode has been submitted,
            // not just that the transfer lock was taken before reading bytes.
            tokio::select! {
                biased;
                result = processor.scan_png(image) => assert_eq!(result, Err(PhotoError::Busy)),
                () = ready(()) => panic!("decoder was not occupied"),
            }
            f.phone
                .sessions
                .try_lock()
                .expect("session lock held during decode")
                .revoke();
            drop(release);
            empty(pending.await, StatusCode::FORBIDDEN).await;
            let control = Paired::new();
            let response = control
                .send(control.request(Body::from(barcode_png())))
                .await;
            assert_eq!(response.status(), StatusCode::OK);
        });
    }

    fn barcode_png() -> Vec<u8> {
        let modules = include_str!("../../../fixtures/retail-codes.txt")
            .lines()
            .next()
            .unwrap()
            .split_ascii_whitespace()
            .last()
            .unwrap();
        encoded_modules(modules)
    }

    fn encoded_modules(modules: &str) -> Vec<u8> {
        let mut row = vec![255; 36];
        for module in modules.bytes() {
            row.extend([if module == b'1' { 0 } else { 255 }; 3]);
        }
        row.extend([255; 36]);
        png(&row)
    }

    #[tokio::test]
    async fn rejects_target_type_and_bounded_body_errors() {
        let f = Paired::new();
        let mut query = f.request(unpollable_body());
        *query.uri_mut() = "/scan/png?extra=1".parse().unwrap();
        empty(f.send(query).await, StatusCode::BAD_REQUEST).await;

        let mut encoded = f.request(unpollable_body());
        encoded.headers_mut().insert(
            header::CONTENT_ENCODING,
            HeaderValue::from_static("identity"),
        );
        empty(f.send(encoded).await, StatusCode::UNSUPPORTED_MEDIA_TYPE).await;

        let mut oversize = f.request(unpollable_body());
        oversize
            .headers_mut()
            .insert(header::CONTENT_LENGTH, (MAX_PHOTO_BYTES + 1).into());
        empty(f.send(oversize).await, StatusCode::PAYLOAD_TOO_LARGE).await;

        let unreadable = Body::from_stream(tokio_stream::once(Err::<Bytes, _>(io::Error::other(
            "synthetic error",
        ))));
        empty(f.send(f.request(unreadable)).await, StatusCode::BAD_REQUEST).await;
    }

    #[tokio::test]
    async fn returns_only_original_code_fields_and_normalized_key() {
        let f = Paired::new();
        for line in include_str!("../../../fixtures/retail-codes.txt").lines() {
            let fields: Vec<_> = line.split_ascii_whitespace().collect();
            let &[format, digits, gtin14, modules] = fields.as_slice() else {
                panic!("malformed synthetic fixture");
            };
            if gtin14 == "reject" {
                continue;
            }
            let response = f
                .send(f.request(Body::from(encoded_modules(modules))))
                .await;
            assert_eq!(response.status(), StatusCode::OK);
            protected(&response);
            assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
            let body = to_bytes(response.into_body(), 128).await.unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({"format": format, "digits": digits, "gtin14": gtin14})
            );
        }
    }

    #[tokio::test]
    async fn distinguishes_no_code_from_invalid_png() {
        let f = Paired::new();
        empty(
            f.send(f.request(Body::from(png(&[255; 128])))).await,
            StatusCode::NO_CONTENT,
        )
        .await;
        empty(
            f.send(f.request(Body::from("not a PNG"))).await,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
    }

    fn png(row: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, row.len() as u32, 16);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&row.repeat(16)).unwrap();
        writer.finish().unwrap();
        bytes
    }
}
