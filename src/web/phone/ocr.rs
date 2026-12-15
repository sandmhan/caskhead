//! Optional paired PNG label review. OCR output is untrusted and never saved.

use super::{Phone, check_post, protect, refusal, scan, upload};
use crate::{
    domain::label_suggestions::Candidate,
    media::{
        Photo, PhotoProcessor,
        ocr::{LabelReview, OcrError, Tesseract},
    },
    web::MediaTransfers,
};
use axum::{
    Extension,
    extract::{Request, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use tokio::sync::Mutex;

/// Serve `POST /ocr` on the opt-in paired entry router with a configured engine.
/// Return original text and all candidates for review, not a selected draft.
/// Each candidate includes its exact source substring; ABV values are in
/// basis points, ages in years, and volumes in millilitres.
pub(super) async fn read_label(
    State(phone): State<Phone>,
    Extension(processor): Extension<MediaTransfers>,
    Extension(engine): Extension<Tesseract>,
    request: Request,
) -> Response {
    review(&phone, &processor, request, |photo| async move {
        engine.read(&photo).await
    })
    .await
    .unwrap_or_else(refusal)
}

async fn review<F>(
    phone: &Phone,
    processor: &Mutex<PhotoProcessor>,
    request: Request,
    recognize: impl FnOnce(Photo) -> F,
) -> Result<Response, StatusCode>
where
    F: Future<Output = Result<LabelReview, OcrError>>,
{
    let (parts, body) = request.into_parts();
    check_post(phone, &parts, "image/png")?;
    let sessions = scan::authorize(phone, &parts.headers).await?;
    let processor = processor
        .try_lock()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    drop(sessions);

    // Reauthorize before using each stage's result, even when it is an error.
    // The transfer slot spans all three stages; session locks do not.
    let body = upload::read(&parts.headers, body).await;
    drop(scan::authorize(phone, &parts.headers).await?);
    let photo = processor.prepare(body?).await;
    drop(scan::authorize(phone, &parts.headers).await?);
    let label = recognize(photo.map_err(scan::decode_status)?).await;
    let _sessions = scan::authorize(phone, &parts.headers).await?;
    let label = label.map_err(ocr_status)?;

    let response = ReviewResponse::from_review(&label).map_err(ocr_status)?;
    let json = serde_json::to_vec(&response).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(protect(
        ([(header::CONTENT_TYPE, "application/json")], json).into_response(),
    ))
}

#[derive(Serialize)]
struct ReviewResponse<'a> {
    text: &'a str,
    names: Vec<SourceCandidate<'a, String>>,
    age_years: Vec<SourceCandidate<'a, u16>>,
    abv: Vec<SourceCandidate<'a, u16>>,
    volume_ml: Vec<SourceCandidate<'a, u32>>,
}

#[derive(Serialize)]
struct SourceCandidate<'a, T> {
    value: &'a T,
    source: &'a str,
}

impl<'a> ReviewResponse<'a> {
    fn from_review(review: &'a LabelReview) -> Result<Self, OcrError> {
        let text = &review.text;
        let suggestions = &review.suggestions;
        Ok(Self {
            text,
            names: with_sources(text, &suggestions.names)?,
            age_years: with_sources(text, &suggestions.age_years)?,
            abv: with_sources(text, &suggestions.abv)?,
            volume_ml: with_sources(text, &suggestions.volume)?,
        })
    }
}

fn with_sources<'a, T>(
    text: &'a str,
    candidates: &'a [Candidate<T>],
) -> Result<Vec<SourceCandidate<'a, T>>, OcrError> {
    candidates
        .iter()
        .map(|candidate| {
            Ok(SourceCandidate {
                value: &candidate.value,
                source: text.get(candidate.source.clone()).ok_or(OcrError::Output)?,
            })
        })
        .collect()
}

fn ocr_status(error: OcrError) -> StatusCode {
    match error {
        OcrError::Busy => StatusCode::TOO_MANY_REQUESTS,
        OcrError::Timeout => StatusCode::REQUEST_TIMEOUT,
        OcrError::Unavailable | OcrError::Failed | OcrError::Output => {
            StatusCode::SERVICE_UNAVAILABLE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ReviewResponse, read_label, review};
    use crate::{
        application::phone_credentials::PhoneSessions,
        domain::label_suggestions::suggest_label,
        media::{
            Photo, PhotoError,
            ocr::{LabelReview, OcrError, Tesseract},
        },
        web::{MediaTransfers, lan_address::LanAddress, phone::Phone},
    };
    use axum::{
        Extension,
        body::{Body, Bytes, to_bytes},
        extract::{ConnectInfo, Request, State},
        http::{StatusCode, header},
        response::Response,
    };
    use serde_json::{Value, json};
    use std::{future::ready, io, net::SocketAddr, sync::Arc};
    use tokio::sync::Mutex;
    use tokio_stream::StreamExt;

    const LABEL: &str = "🥃 Réserve\r\n Name:  Édition <Rye>  \r\nNAME: Oak\n8 years⁄12 years\n40%/46.25%/40% • 75 cl / 700mL\n";

    fn recognized(text: &str) -> LabelReview {
        LabelReview {
            text: text.to_owned(),
            suggestions: suggest_label(Some(text)).unwrap(),
        }
    }

    #[test]
    fn missing_fields_stay_empty_and_original_text_stays_exact() {
        for text in ["", "🥃 Réserve 12 46 750\r\n"] {
            let label = recognized(text);
            let response = ReviewResponse::from_review(&label).unwrap();
            assert_eq!(response.text, text);
            assert!(response.names.is_empty());
            assert!(response.age_years.is_empty());
            assert!(response.abv.is_empty());
            assert!(response.volume_ml.is_empty());
        }
    }

    #[test]
    fn projection_keeps_utf8_substrings_and_conflicting_values_in_order() {
        let label = recognized(LABEL);
        let response = ReviewResponse::from_review(&label).unwrap();
        let names = response
            .names
            .iter()
            .map(|c| (c.value.as_str(), c.source))
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                ("Édition <Rye>", "Name:  Édition <Rye>"),
                ("Oak", "NAME: Oak")
            ]
        );
        let abv = response
            .abv
            .iter()
            .map(|c| (*c.value, c.source))
            .collect::<Vec<_>>();
        assert_eq!(abv, [(4000, "40%"), (4625, "46.25%"), (4000, "40%")]);
        let ages = response
            .age_years
            .iter()
            .map(|c| (*c.value, c.source))
            .collect::<Vec<_>>();
        assert_eq!(ages, [(8, "8 years"), (12, "12 years")]);
        let volumes = response
            .volume_ml
            .iter()
            .map(|c| (*c.value, c.source))
            .collect::<Vec<_>>();
        assert_eq!(volumes, [(750, "75 cl"), (700, "700mL")]);
    }

    #[test]
    fn invalid_utf8_source_range_withholds_the_review() {
        let mut label = recognized("🥃 40%");
        label.suggestions.abv[0].source = 1..5;
        assert!(matches!(
            ReviewResponse::from_review(&label),
            Err(OcrError::Output)
        ));
    }

    struct Paired {
        phone: Phone,
        transfers: MediaTransfers,
        peer: SocketAddr,
        cookie: String,
        csrf: String,
    }

    impl Paired {
        fn new() -> Self {
            let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
            let peer: SocketAddr = "192.168.1.20:12345".parse().unwrap();
            let mut sessions = PhoneSessions::default();
            let pin = sessions.challenge().unwrap();
            let credentials = sessions.redeem(peer.ip(), pin.digits()).unwrap();
            let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
            Self {
                phone: Phone {
                    address,
                    sessions: Arc::new(Mutex::new(sessions)),
                },
                transfers: MediaTransfers::default(),
                peer,
                cookie: format!("caskhead_phone={}", hex(credentials.token())),
                csrf: hex(credentials.csrf()),
            }
        }

        fn request(&self, body: Body) -> Request {
            Request::post("/ocr")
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
            let cwd = std::env::current_dir().unwrap();
            let engine =
                Tesseract::new(cwd.join("unused-engine"), cwd.join("unused-data")).unwrap();
            read_label(
                State(self.phone.clone()),
                Extension(self.transfers.clone()),
                Extension(engine),
                request,
            )
            .await
        }
    }

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::Grayscale);
        encoder
            .add_text_chunk("Comment".into(), "synthetic".into())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[127]).unwrap();
        writer.finish().unwrap();
        assert!(bytes.windows(4).any(|w| w == b"tEXt"));
        bytes
    }

    fn unread_body() -> Body {
        Body::from_stream(
            tokio_stream::once(()).map(|()| -> Result<Bytes, io::Error> {
                panic!("rejected upload body was polled");
            }),
        )
    }

    fn protected(response: &Response) {
        let headers = response.headers();
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
        assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert!(headers.contains_key(header::CONTENT_SECURITY_POLICY));
        assert!(!headers.contains_key(header::SET_COOKIE));
    }

    async fn empty(response: Response, status: StatusCode) {
        assert_eq!(response.status(), status);
        protected(&response);
        assert!(to_bytes(response.into_body(), 0).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn checks_pairing_before_admission_and_never_polls_a_denied_or_busy_body() {
        let f = Paired::new();
        let _transfer = f.transfers.try_lock().unwrap();
        for name in [
            header::ORIGIN,
            header::COOKIE,
            "x-caskhead-csrf".parse().unwrap(),
        ] {
            let mut request = f.request(unread_body());
            request.headers_mut().remove(name);
            empty(f.send(request).await, StatusCode::FORBIDDEN).await;
        }
        let response = tokio::select! {
            biased;
            response = f.send(f.request(unread_body())) => response,
            () = ready(()) => panic!("request waited for a busy transfer slot"),
        };
        empty(response, StatusCode::TOO_MANY_REQUESTS).await;
    }

    #[tokio::test]
    async fn returns_exact_utf8_json_and_all_conflicts_from_a_reencoded_png() {
        let f = Paired::new();
        let response = review(
            &f.phone,
            &f.transfers,
            f.request(Body::from(png())),
            |photo: Photo| async move {
                assert_eq!(photo.dimensions(), (1, 1));
                assert!(!photo.png().windows(4).any(|w| w == b"tEXt"));
                Ok(recognized(LABEL))
            },
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        protected(&response);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let body = to_bytes(response.into_body(), 2048).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({
                "text": LABEL,
                "names": [{"value": "Édition <Rye>", "source": "Name:  Édition <Rye>"}, {"value": "Oak", "source": "NAME: Oak"}],
                "age_years": [{"value": 8, "source": "8 years"}, {"value": 12, "source": "12 years"}],
                "abv": [{"value": 4000, "source": "40%"}, {"value": 4625, "source": "46.25%"}, {"value": 4000, "source": "40%"}],
                "volume_ml": [{"value": 750, "source": "75 cl"}, {"value": 700, "source": "700mL"}],
            })
        );
    }

    #[tokio::test]
    async fn invalid_png_and_engine_errors_are_empty_and_protected() {
        let f = Paired::new();
        empty(
            f.send(f.request(Body::from("not PNG"))).await,
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .await;
        for (error, status) in [
            (OcrError::Busy, StatusCode::TOO_MANY_REQUESTS),
            (OcrError::Timeout, StatusCode::REQUEST_TIMEOUT),
            (OcrError::Unavailable, StatusCode::SERVICE_UNAVAILABLE),
            (OcrError::Failed, StatusCode::SERVICE_UNAVAILABLE),
            (OcrError::Output, StatusCode::SERVICE_UNAVAILABLE),
        ] {
            let response = review(&f.phone, &f.transfers, f.request(Body::from(png())), |_| {
                ready(Err(error))
            })
            .await
            .unwrap_or_else(super::refusal);
            empty(response, status).await;
        }
    }

    #[tokio::test]
    async fn revocation_while_polling_upload_hides_the_body_error() {
        let f = Paired::new();
        let sessions = f.phone.sessions.clone();
        let body = Body::from_stream(tokio_stream::once(()).map(
            move |()| -> Result<Bytes, io::Error> {
                sessions
                    .try_lock()
                    .expect("session lock held during upload")
                    .revoke();
                Err(io::Error::other("synthetic upload error"))
            },
        ));
        empty(f.send(f.request(body)).await, StatusCode::FORBIDDEN).await;
        assert!(f.transfers.try_lock().is_ok());
    }

    #[test]
    fn revocation_while_preparing_hides_the_decode_error() {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .max_blocking_threads(1)
            .build()
            .unwrap()
            .block_on(async {
                let f = Paired::new();
                let processor = f.transfers.try_lock().unwrap().clone();
                let (release, wait) = tokio::sync::oneshot::channel::<()>();
                let (started, running) = tokio::sync::oneshot::channel();
                let blocker = tokio::task::spawn_blocking(move || {
                    started.send(()).unwrap();
                    let _ = wait.blocking_recv();
                });
                running.await.unwrap();
                // The signature passes preflight but the worker will reject the file.
                let pending = f.send(f.request(Body::from(&b"\x89PNG\r\n\x1a\n"[..])));
                tokio::pin!(pending);
                tokio::select! {
                    biased;
                    response = &mut pending => panic!("unexpected early response: {}", response.status()),
                    () = ready(()) => (),
                }
                tokio::select! {
                    biased;
                    result = processor.prepare(png()) => assert!(matches!(result, Err(PhotoError::Busy))),
                    () = ready(()) => panic!("PNG worker was not occupied"),
                }
                f.phone
                    .sessions
                    .try_lock()
                    .expect("session lock held during prepare")
                    .revoke();
                drop(release);
                empty(pending.await, StatusCode::FORBIDDEN).await;
                blocker.await.unwrap();
            });
    }

    #[tokio::test]
    async fn revocation_during_recognition_hides_both_review_and_error() {
        for result in [Ok(recognized(LABEL)), Err(OcrError::Timeout)] {
            let f = Paired::new();
            let response = review(
                &f.phone,
                &f.transfers,
                f.request(Body::from(png())),
                |_| async {
                    assert!(
                        f.transfers.try_lock().is_err(),
                        "transfer slot released during OCR"
                    );
                    f.phone
                        .sessions
                        .try_lock()
                        .expect("session lock held during OCR")
                        .revoke();
                    result
                },
            )
            .await
            .unwrap_or_else(super::refusal);
            empty(response, StatusCode::FORBIDDEN).await;
            assert!(f.transfers.try_lock().is_ok());
        }
    }
}
