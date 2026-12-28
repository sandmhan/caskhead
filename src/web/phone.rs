//! Entry-side pairing. The owner endpoints belong on a separate listener.
use super::{
    lan_address::LanAddress,
    phone_entry,
    phone_response::{pairing_response, protect, refusal},
    pwa,
};
use crate::{
    application::phone_credentials::PhoneSessions,
    domain::{Acquisition, Barcode, Symbology},
    storage::barcodes,
};
use axum::{
    Extension, Router,
    body::to_bytes,
    extract::{ConnectInfo, Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::{net::SocketAddr, sync::Arc};
use tokio::sync::{Mutex, MutexGuard};

#[cfg(feature = "ocr")]
mod ocr;
mod scan;
mod upload;
#[cfg(feature = "ocr")]
pub(super) use upload::read as read_photo_upload;

#[cfg(feature = "ocr")]
use crate::media::ocr::Tesseract;

#[derive(Clone)]
struct Phone {
    address: LanAddress,
    sessions: Arc<Mutex<PhoneSessions>>,
}

/// Build the public `/mobile` PIN page, its script and `POST /pair/redeem`
/// for direct HTTP. No inventory routes. Does not bind a socket.
/// Use the configured address for Host and Origin, and [`super::serve`] for
/// transport peer identity. Never mount owner routes on this router. Share
/// one session lock with authenticated owner challenge and revocation actions.
///
/// ```
/// use caskhead::web::{lan_address::LanAddress, phone_router};
/// let endpoint = LanAddress::parse("192.168.1.10", 8080).unwrap();
/// let sessions = Default::default();
/// let router = phone_router(endpoint, sessions);
/// ```
pub fn phone_router(address: LanAddress, sessions: Arc<Mutex<PhoneSessions>>) -> Router {
    pairing_routes(Page::Pairing).with_state(Phone { address, sessions })
}

/// Opt into the `/mobile` entry form and the entry API in addition to
/// [`phone_router`] pairing. A paired phone may create a new release with one
/// sealed bottle (`POST /bottles`) or confirm a sealed bottle for an exact,
/// reviewed barcode choice (`POST /bottles/mapped`). Neither route
/// lets the phone edit or list the catalog. Share the session lock with the
/// loopback owner controls. No listener is opened.
///
/// `/scan` uses the bottle route's target, Host, Origin, JSON, phone cookie
/// and CSRF controls. Send at most 256 bytes with exactly two string fields,
/// e.g. `{"format":"EAN_8","digits":"00000116"}`. The format must be one of
/// `UPC_A`, `UPC_E`, `EAN_8` or `EAN_13`. After authorization (403 on denial),
/// malformed JSON or shape returns 400, and an invalid format or code returns
/// 422. Success returns 200, plain text containing only the 14-digit GTIN key,
/// with `Cache-Control: no-store`. `/scan` does not read or write the catalog.
///
/// `/scan/choices` accepts the same request and authorization. It returns
/// no-store JSON with `gtin14` and `choices` (empty for an unknown code). Each
/// active choice has only `release` (32 lowercase hex digits), `revision`
/// (decimal string), `name`, `brand` (string or null) and `package_ml` (integer).
/// The read does not save anything. More than 256 active choices returns an
/// empty 409; other lookup failures return an empty 500.
///
/// `/scan/png` accepts a raw `image/png` body (at most 10 MiB) with the same
/// target, Host, Origin, peer, phone cookie and CSRF controls. It returns
/// no-store JSON with `format`, `digits` and `gtin14`, or 204 for a valid
/// image without a consistent code. This API does not look up or save anything.
///
/// ```no_run
/// # fn example(pool: &sqlx::SqlitePool) {
/// use caskhead::web::{lan_address::LanAddress, phone_router_with_entry};
/// let endpoint = LanAddress::parse("192.168.1.10", 8080).unwrap();
/// let sessions = Default::default();
/// let router = phone_router_with_entry(endpoint, sessions, pool);
/// # }
/// ```
pub fn phone_router_with_entry(
    address: LanAddress,
    sessions: Arc<Mutex<PhoneSessions>>,
    pool: &sqlx::SqlitePool,
) -> Router {
    build_entry(address, sessions, pool, Default::default())
}

/// Build a phone entry router with `POST /ocr` enabled by an explicit local
/// engine. It shares one upload slot with `/scan/png`. Like
/// [`phone_router_with_entry`], this does not bind a listener. Use
/// [`super::paired_routers_with_ocr`] to share admission with desktop photos.
#[cfg(feature = "ocr")]
pub fn phone_router_with_ocr(
    address: LanAddress,
    sessions: Arc<Mutex<PhoneSessions>>,
    pool: &sqlx::SqlitePool,
    engine: Tesseract,
) -> Router {
    build_entry_with_ocr(address, sessions, pool, Default::default(), engine)
}

pub(super) fn build_entry(
    address: LanAddress,
    sessions: Arc<Mutex<PhoneSessions>>,
    pool: &sqlx::SqlitePool,
    transfers: super::MediaTransfers,
) -> Router {
    entry_routes(pool, transfers, false).with_state(Phone { address, sessions })
}

#[cfg(feature = "ocr")]
pub(super) fn build_entry_with_ocr(
    address: LanAddress,
    sessions: Arc<Mutex<PhoneSessions>>,
    pool: &sqlx::SqlitePool,
    transfers: super::MediaTransfers,
    engine: Tesseract,
) -> Router {
    entry_routes(pool, transfers.clone(), true)
        .route("/ocr", post(ocr::read_label).layer(Extension(engine)))
        .route(
            "/bottles/label",
            post(create_with_label).layer(Extension(pool.clone())),
        )
        .layer(Extension(transfers))
        .with_state(Phone { address, sessions })
}

fn entry_routes(
    pool: &sqlx::SqlitePool,
    transfers: super::MediaTransfers,
    label_reader: bool,
) -> Router<Phone> {
    let purchase = post(create).layer(Extension(pool.clone()));
    pairing_routes(Page::Entry { label_reader })
        .route("/bottles", purchase.clone())
        .route("/bottles/mapped", purchase)
        .route("/scan", post(manual_scan))
        .route(
            "/scan/png",
            post(scan::scan_png).layer(Extension(transfers)),
        )
        .route(
            "/scan/choices",
            post(scan_choices).layer(Extension(pool.clone())),
        )
}

#[derive(Clone, Copy)]
enum Page {
    Pairing,
    Entry { label_reader: bool },
}

fn pairing_routes(page: Page) -> Router<Phone> {
    let assets = get(move |state, request| asset(state, request, page));
    let router = Router::new()
        .route("/mobile", assets.clone())
        .route("/mobile.webmanifest", assets.clone())
        .route("/mobile-icon-180.png", assets.clone())
        .route("/mobile-icon-192.png", assets.clone())
        .route("/mobile-icon-512.png", assets.clone())
        .route("/mobile-pair.js", assets.clone())
        .route("/pair/redeem", post(redeem));
    if matches!(page, Page::Entry { .. }) {
        router
            .route("/mobile-entry.js", assets.clone())
            .route("/mobile-jpeg.js", assets.clone())
            .route("/mobile-convert.js", assets.clone())
            .route("/mobile-entry.css", assets)
    } else {
        router
    }
}

fn mobile_page(page: Page) -> Response {
    let template = include_str!("mobile-pair.html");
    let (html, policy) = if let Page::Entry { label_reader } = page {
        let options: String = Acquisition::currencies()
            .map(|code| {
                let escaped = code
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                format!("<option>{escaped}</option>")
            })
            .collect();
        let form = include_str!("mobile-entry.html").replace("<!--currency-options-->", &options);
        let reader = if label_reader {
            " data-label-reader"
        } else {
            ""
        };
        let form = form.replacen(
            r#"<template id="mobile-entry">"#,
            &format!(r#"<template id="mobile-entry"{reader}>"#),
            1,
        );
        let form = if super::candidate() {
            form.replace(
                r#"<select id="phone-entry-choice">"#,
                r#"<select id="phone-entry-choice" data-explicit-choice>"#,
            )
        } else {
            form
        };
        let html = template
            .replace(
                "<!--entry-assets-->",
                concat!(
                    r#"<link rel="stylesheet" href="/mobile-entry.css">"#,
                    r#"<script defer src="/mobile-jpeg.js"></script>"#,
                    r#"<script defer src="/mobile-convert.js"></script>"#,
                    r#"<script defer src="/mobile-entry.js"></script>"#,
                ),
            )
            .replace("<!--entry-form-->", &form);
        (
            html,
            "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; manifest-src 'self'; img-src 'self'; frame-ancestors 'none'; form-action 'none'; base-uri 'none'",
        )
    } else {
        (
            template.to_owned(),
            "default-src 'none'; script-src 'self'; connect-src 'self'; manifest-src 'self'; img-src 'self'; frame-ancestors 'none'; form-action 'none'; base-uri 'none'",
        )
    };
    let mut page = protect(Html(html).into_response());
    page.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(policy),
    );
    page
}

async fn asset(State(phone): State<Phone>, request: Request, page: Page) -> Response {
    let entry = matches!(page, Page::Entry { .. });
    let uri = request.uri();
    if uri.authority().is_some() || uri.query().is_some() {
        return refusal(StatusCode::BAD_REQUEST);
    }
    let hosts = request.headers().get_all(header::HOST);
    if !phone
        .address
        .matches_host(hosts.iter().map(HeaderValue::as_bytes))
    {
        return refusal(StatusCode::FORBIDDEN);
    }
    match uri.path() {
        "/mobile" => mobile_page(page),
        "/mobile.webmanifest" => protect(pwa::manifest(include_str!("pwa/mobile.webmanifest"))),
        "/mobile-icon-180.png" => protect(pwa::icon(pwa::SMALL)),
        "/mobile-icon-192.png" => protect(pwa::icon(pwa::MEDIUM)),
        "/mobile-icon-512.png" => protect(pwa::icon(pwa::LARGE)),
        "/mobile-pair.js" => script(include_str!("mobile-pair.js")),
        "/mobile-entry.js" if entry => script(concat!(
            include_str!("price.js"),
            "\n",
            include_str!("label-review.js"),
            "\n",
            include_str!("mobile-entry.js")
        )),
        "/mobile-jpeg.js" if entry => script(include_str!("mobile-jpeg.js")),
        "/mobile-convert.js" if entry => script(include_str!("mobile-convert.js")),
        "/mobile-entry.css" if entry => protect(
            (
                [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                if super::candidate() {
                    concat!(
                        include_str!("mobile-entry.css"),
                        include_str!("palette.css"),
                        include_str!("mobile-workspace.css")
                    )
                } else {
                    include_str!("mobile-entry.css")
                },
            )
                .into_response(),
        ),
        _ => refusal(StatusCode::NOT_FOUND),
    }
}

fn script(source: &'static str) -> Response {
    protect(
        (
            [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
            source,
        )
            .into_response(),
    )
}

fn check_post(
    phone: &Phone,
    parts: &axum::http::request::Parts,
    media_type: &str,
) -> Result<SocketAddr, StatusCode> {
    if parts.uri.authority().is_some() || parts.uri.query().is_some() {
        return Err(StatusCode::BAD_REQUEST);
    }
    if !phone.address.matches_mutation(&parts.headers) {
        return Err(StatusCode::FORBIDDEN);
    }
    let Some(&ConnectInfo(peer)) = parts.extensions.get::<ConnectInfo<SocketAddr>>() else {
        return Err(StatusCode::FORBIDDEN);
    };
    let mut types = parts.headers.get_all(header::CONTENT_TYPE).iter();
    if !types.next().is_some_and(|value| value == media_type)
        || types.next().is_some()
        || parts.headers.contains_key(header::CONTENT_ENCODING)
    {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    Ok(peer)
}

async fn create(
    State(phone): State<Phone>,
    Extension(pool): Extension<sqlx::SqlitePool>,
    request: Request,
) -> Response {
    let (parts, body) = request.into_parts();
    if let Err(status) = check_post(&phone, &parts, "application/json") {
        return refusal(status);
    }
    let Ok(body) = to_bytes(body, phone_entry::MAX_BODY).await else {
        return refusal(StatusCode::PAYLOAD_TOO_LARGE);
    };
    let status = match parts.uri.path() {
        "/bottles" => {
            phone_entry::save(
                &phone.address,
                &phone.sessions,
                &pool,
                &parts.headers,
                &body,
            )
            .await
        }
        "/bottles/mapped" => {
            phone_entry::save_mapped(
                &phone.address,
                &phone.sessions,
                &pool,
                &parts.headers,
                &body,
            )
            .await
        }
        _ => StatusCode::NOT_FOUND,
    };
    protect(status.into_response())
}

#[cfg(feature = "ocr")]
async fn create_with_label(
    State(phone): State<Phone>,
    Extension(pool): Extension<sqlx::SqlitePool>,
    Extension(transfers): Extension<super::MediaTransfers>,
    request: Request,
) -> Response {
    async fn save(
        phone: &Phone,
        pool: &sqlx::SqlitePool,
        transfers: &super::MediaTransfers,
        request: Request,
    ) -> Result<StatusCode, StatusCode> {
        let (parts, body) = request.into_parts();
        check_post(phone, &parts, "application/json")?;
        drop(scan::authorize(phone, &parts.headers).await?);
        let slot = transfers
            .try_lock()
            .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
        let body = to_bytes(body, super::label::CONFIRM_LIMIT).await;
        drop(scan::authorize(phone, &parts.headers).await?);
        let body = body.map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
        Ok(phone_entry::save_entry(
            &phone.address,
            &phone.sessions,
            pool,
            &parts.headers,
            &body,
            Some(&slot),
        )
        .await)
    }
    match save(&phone, &pool, &transfers, request).await {
        Ok(status) => protect(status.into_response()),
        Err(status) => refusal(status),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManualCode {
    format: String,
    digits: String,
}

async fn authorized_scan(
    phone: &Phone,
    request: Request,
) -> Result<(Barcode, MutexGuard<'_, PhoneSessions>), StatusCode> {
    let (parts, body) = request.into_parts();
    check_post(phone, &parts, "application/json")?;
    let body = to_bytes(body, 256)
        .await
        .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    // Authorize after receiving the body so a slow client cannot hold the
    // session lock, and before disclosing anything about the submitted code.
    let mut sessions = phone.sessions.lock().await;
    if !phone
        .address
        .authorize_entry_write(&parts.headers, &mut sessions)
    {
        return Err(StatusCode::FORBIDDEN);
    }
    // Serde's derived struct deserializer also accepts positional arrays.
    if !body.trim_ascii_start().starts_with(b"{") {
        return Err(StatusCode::BAD_REQUEST);
    }
    let code: ManualCode = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let symbology = match code.format.as_str() {
        "UPC_A" => Symbology::UpcA,
        "UPC_E" => Symbology::UpcE,
        "EAN_8" => Symbology::Ean8,
        "EAN_13" => Symbology::Ean13,
        _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    let barcode =
        Barcode::new(symbology, &code.digits).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    Ok((barcode, sessions))
}

async fn manual_scan(State(phone): State<Phone>, request: Request) -> Response {
    match authorized_scan(&phone, request).await {
        Ok((barcode, _sessions)) => protect(barcode.gtin14().to_owned().into_response()),
        Err(status) => refusal(status),
    }
}

#[derive(Serialize)]
struct ScanChoices<'a> {
    gtin14: &'a str,
    choices: Vec<ScanChoice>,
}

#[derive(Serialize)]
struct ScanChoice {
    release: String,
    revision: String,
    name: String,
    brand: Option<String>,
    package_ml: u32,
}

async fn scan_choices(
    State(phone): State<Phone>,
    Extension(pool): Extension<sqlx::SqlitePool>,
    request: Request,
) -> Response {
    let (barcode, sessions) = match authorized_scan(&phone, request).await {
        Ok(scan) => scan,
        Err(status) => return refusal(status),
    };
    // Serialize lookup with revocation and replacement pairing. This is a
    // read only: cancellation cannot leave a late commit behind.
    let result = barcodes::entry_choices(&pool, &barcode).await;
    drop(sessions);
    let choices = match result {
        Ok(choices) => choices,
        Err(barcodes::Error::TooManyChoices) => return refusal(StatusCode::CONFLICT),
        Err(_) => return refusal(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let reply = ScanChoices {
        gtin14: barcode.gtin14(),
        choices: choices
            .into_iter()
            .map(|choice| ScanChoice {
                release: format!("{:032x}", u128::from_be_bytes(choice.release_id.0)),
                revision: choice.revision.to_string(),
                name: choice.name,
                brand: choice.brand,
                package_ml: choice.package_ml.get(),
            })
            .collect(),
    };
    let Ok(body) = serde_json::to_vec(&reply) else {
        return refusal(StatusCode::INTERNAL_SERVER_ERROR);
    };
    protect(([(header::CONTENT_TYPE, "application/json")], body).into_response())
}

async fn redeem(State(phone): State<Phone>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let peer = match check_post(&phone, &parts, "text/plain") {
        Ok(peer) => peer,
        Err(status) => return refusal(status),
    };

    // Never hold the session lock while waiting on the client. Pass even a
    // malformed submission to the gate, without testing any truncated prefix.
    let pin = to_bytes(body, 8).await;
    let mut sessions = phone.sessions.lock().await;
    let Ok(pin) = pin else {
        let _ = sessions.redeem(peer.ip(), b"");
        return refusal(StatusCode::PAYLOAD_TOO_LARGE);
    };
    match sessions.redeem(peer.ip(), &pin) {
        Some(credentials) => pairing_response(credentials),
        None => refusal(StatusCode::UNAUTHORIZED),
    }
}

#[cfg(test)]
mod manual_scan_tests {
    use super::*;
    use axum::{body::Body, http::Method};
    use hyper::service::Service;
    use hyper_util::service::TowerToHyperService;
    use serde_json::{Value, json};
    use sqlx::SqlitePool;

    #[tokio::test]
    async fn price_options_render_only_on_entry_with_or_without_label_reader() {
        async fn html(page: Page) -> String {
            let body = to_bytes(mobile_page(page).into_body(), usize::MAX)
                .await
                .unwrap();
            String::from_utf8(body.to_vec()).unwrap()
        }
        let pin = html(Page::Pairing).await;
        assert!(!pin.contains("phone-entry-currency"));
        for label_reader in [false, true] {
            let entry = html(Page::Entry { label_reader }).await;
            assert_eq!(entry.contains("data-label-reader"), label_reader);
            assert!(!entry.contains("<!--currency-options-->"));
            let options = entry
                .split("id=\"phone-entry-currency\"")
                .nth(1)
                .unwrap()
                .split("</select>")
                .next()
                .unwrap();
            assert!(options.contains("<option value=\"\">Unknown</option>"));
            for code in crate::domain::Acquisition::currencies() {
                assert!(
                    options.contains(&format!("<option>{code}</option>")),
                    "missing {code}"
                );
            }
            assert_eq!(
                options.matches("<option").count(),
                crate::domain::Acquisition::currencies().count() + 1
            );
        }
    }

    const VALID: &str = r#"{"format":"EAN_8","digits":"00000116"}"#;
    const CHOICES: &str = "/scan/choices";

    struct Fixture {
        path: &'static str,
        entry: Router,
        pairing_only: Router,
        phone: Phone,
        cookie: HeaderValue,
        csrf: HeaderValue,
    }

    impl Fixture {
        async fn paired(path: &'static str) -> Self {
            let pool = sqlx::sqlite::SqlitePoolOptions::new()
                .connect_lazy("sqlite::memory:")
                .unwrap();
            // /scan works without a database; /scan/choices must fail closed.
            pool.close().await;
            Self::with_pool(path, &pool)
        }

        fn with_pool(path: &'static str, pool: &SqlitePool) -> Self {
            let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
            let mut sessions = PhoneSessions::default();
            let pin = sessions.challenge().unwrap();
            let credentials = sessions.redeem(peer().ip(), pin.digits()).unwrap();
            let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
            let cookie = format!("caskhead_phone={}", hex(credentials.token()))
                .parse()
                .unwrap();
            let csrf = hex(credentials.csrf()).parse().unwrap();
            let sessions = Arc::new(Mutex::new(sessions));
            Self {
                path,
                entry: phone_router_with_entry(address.clone(), sessions.clone(), pool),
                pairing_only: phone_router(address.clone(), sessions.clone()),
                phone: Phone { address, sessions },
                cookie,
                csrf,
            }
        }

        fn request(&self, body: impl Into<Body>) -> Request {
            Request::post(self.path)
                .header(header::HOST, self.phone.address.host())
                .header(header::ORIGIN, self.phone.address.origin())
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, self.cookie.clone())
                .header("x-caskhead-csrf", self.csrf.clone())
                .extension(ConnectInfo(peer()))
                .body(body.into())
                .unwrap()
        }
    }

    fn peer() -> SocketAddr {
        "192.168.1.20:12345".parse().unwrap()
    }

    async fn send(router: &Router, request: Request) -> Response {
        TowerToHyperService::new(router.clone())
            .call(request)
            .await
            .unwrap()
    }

    fn assert_protected(response: &Response) {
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

    async fn expect(router: &Router, request: Request, status: StatusCode, body: &str) {
        let response = send(router, request).await;
        assert_eq!(response.status(), status);
        assert_protected(&response);
        if status == StatusCode::OK {
            assert_eq!(
                response.headers()[header::CONTENT_TYPE],
                "text/plain; charset=utf-8"
            );
        }
        let actual = to_bytes(response.into_body(), 14).await.unwrap();
        assert_eq!(&actual[..], body.as_bytes());
    }

    #[tokio::test]
    async fn returns_only_the_gtin_on_the_opt_in_post_route() {
        let f = Fixture::paired("/scan").await;
        for (format, digits, gtin) in [
            ("UPC_A", "012000003455", "00012000003455"),
            ("UPC_E", "00000116", "00000100000016"),
            ("EAN_8", "00000116", "00000000000116"),
            ("EAN_13", "0012000003455", "00012000003455"),
        ] {
            let body = format!(r#"{{"format":"{format}","digits":"{digits}"}}"#);
            expect(&f.entry, f.request(body), StatusCode::OK, gtin).await;
        }
        assert_eq!(
            send(&f.pairing_only, f.request(VALID)).await.status(),
            StatusCode::NOT_FOUND
        );
        let mut request = f.request(VALID);
        *request.method_mut() = Method::GET;
        assert_eq!(
            send(&f.entry, request).await.status(),
            StatusCode::METHOD_NOT_ALLOWED
        );
    }

    #[tokio::test]
    async fn separates_bad_shape_invalid_codes_and_body_limit() {
        let f = Fixture::paired("/scan").await;
        check_scan_shapes(&f, StatusCode::OK, "00000000000116").await;
    }

    async fn check_scan_shapes(f: &Fixture, at_limit: StatusCode, response: &str) {
        for body in [
            r#"{"format":"EAN_8","digits":"00000116""#,
            r#"["EAN_8","00000116"]"#,
            r#"{"digits":"00000116"}"#,
            r#"{"format":"EAN_8","digits":116}"#,
            r#"{"format":null,"digits":"00000116"}"#,
            r#"{"format":"EAN_8","format":"EAN_8","digits":"00000116"}"#,
            r#"{"format":"EAN_8","digits":"00000116","extra":true}"#,
            r#"{"format":"EAN_8","digits":"00000116"}{}"#,
        ] {
            expect(&f.entry, f.request(body), StatusCode::BAD_REQUEST, "").await;
        }
        for body in [
            r#"{"format":"ean_8","digits":"00000116"}"#,
            r#"{"format":"EAN_8 ","digits":"00000116"}"#,
            r#"{"format":"EAN_8","digits":"00000117"}"#,
            r#"{"format":"EAN_8","digits":"116"}"#,
            r#"{"format":"EAN_8","digits":"\uff100000116"}"#,
        ] {
            expect(
                &f.entry,
                f.request(body),
                StatusCode::UNPROCESSABLE_ENTITY,
                "",
            )
            .await;
        }
        let limit = VALID.to_owned() + &" ".repeat(256 - VALID.len());
        expect(&f.entry, f.request(limit.clone()), at_limit, response).await;
        expect(
            &f.entry,
            f.request(limit + " "),
            StatusCode::PAYLOAD_TOO_LARGE,
            "",
        )
        .await;
    }

    #[tokio::test]
    async fn enforces_post_controls_and_checks_session_before_validation() {
        check_post_controls(&Fixture::paired("/scan").await).await;
    }

    async fn check_post_controls(f: &Fixture) {
        for target in [
            format!("{}?x=1", f.path),
            format!("{}{}", f.phone.address.origin(), f.path),
        ] {
            let mut request = f.request(VALID);
            *request.uri_mut() = target.parse().unwrap();
            expect(&f.entry, request, StatusCode::BAD_REQUEST, "").await;
        }
        let mut request = f.request(VALID);
        request.extensions_mut().remove::<ConnectInfo<SocketAddr>>();
        expect(&f.entry, request, StatusCode::FORBIDDEN, "").await;
        for name in [
            header::HOST,
            header::ORIGIN,
            header::COOKIE,
            "x-caskhead-csrf".parse().unwrap(),
        ] {
            let mut request = f.request("not JSON");
            request.headers_mut().remove(name);
            expect(&f.entry, request, StatusCode::FORBIDDEN, "").await;
        }
        for (name, value, status) in [
            (header::HOST, "example.invalid", StatusCode::FORBIDDEN),
            (
                header::ORIGIN,
                "http://example.invalid",
                StatusCode::FORBIDDEN,
            ),
            (
                header::CONTENT_TYPE,
                "application/json; charset=utf-8",
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
            ),
            (
                header::CONTENT_ENCODING,
                "identity",
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
            ),
        ] {
            let mut request = f.request(VALID);
            request
                .headers_mut()
                .insert(name, HeaderValue::from_static(value));
            expect(&f.entry, request, status, "").await;
        }
        let mut request = f.request(VALID);
        request.headers_mut().append(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        expect(&f.entry, request, StatusCode::UNSUPPORTED_MEDIA_TYPE, "").await;
        let mut request = f.request(r#"{"format":"EAN_8","digits":"00000117"}"#);
        request
            .headers_mut()
            .append("x-caskhead-csrf", f.csrf.clone());
        expect(&f.entry, request, StatusCode::FORBIDDEN, "").await;
        f.phone.sessions.lock().await.revoke();
        expect(&f.entry, f.request(VALID), StatusCode::FORBIDDEN, "").await;
    }

    #[tokio::test]
    async fn choices_enforce_controls_and_hide_closed_pool_failure() {
        let f = Fixture::paired(CHOICES).await;
        assert_eq!(
            send(&f.pairing_only, f.request(VALID)).await.status(),
            StatusCode::NOT_FOUND
        );
        let mut request = f.request(VALID);
        *request.method_mut() = Method::GET;
        assert_eq!(
            send(&f.entry, request).await.status(),
            StatusCode::METHOD_NOT_ALLOWED
        );
        expect(
            &f.entry,
            f.request(VALID),
            StatusCode::INTERNAL_SERVER_ERROR,
            "",
        )
        .await;
        check_scan_shapes(&f, StatusCode::INTERNAL_SERVER_ERROR, "").await;
        check_post_controls(&f).await;
    }

    async fn choices_json(response: Response) -> Value {
        assert_eq!(response.status(), StatusCode::OK);
        assert_protected(&response);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    #[tokio::test]
    async fn choices_return_only_entry_fields_and_conflict_on_overflow() {
        let dir = tempfile::tempdir().unwrap();
        let writer = crate::storage::open(dir.path()).await.unwrap();
        sqlx::query(
            "INSERT INTO release (id, name, brand, revision, notes) VALUES
             (X'000000000000000000000000000000AB', 'Sample <Rye>', 'Example', 9007199254740993, 'Not for entry'),
             (X'ABCDEF01234567890000000000000001', 'Sample Malt', NULL, 1, NULL)",
        )
        .execute(&writer)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO barcode (gtin14, release_id, package_ml) VALUES
             ('00000000000116', X'ABCDEF01234567890000000000000001', 700),
             ('00000000000116', X'000000000000000000000000000000AB', 4294967295)",
        )
        .execute(&writer)
        .await
        .unwrap();
        // The lookup must work with a read-only pool, even after catalog changes.
        let reader = crate::storage::open_current_read_only(dir.path())
            .await
            .unwrap();
        let f = Fixture::with_pool(CHOICES, &reader);
        assert_eq!(
            choices_json(send(&f.entry, f.request(VALID)).await).await,
            json!({"gtin14": "00000000000116", "choices": [
                {"release": "000000000000000000000000000000ab", "revision": "9007199254740993",
                 "name": "Sample <Rye>", "brand": "Example", "package_ml": u32::MAX},
                {"release": "abcdef01234567890000000000000001", "revision": "1",
                 "name": "Sample Malt", "brand": null, "package_ml": 700}
            ]})
        );
        sqlx::query(
            "WITH RECURSIVE sizes(ml) AS (VALUES(1) UNION ALL SELECT ml + 1 FROM sizes WHERE ml < 255)
             INSERT INTO barcode (gtin14, release_id, package_ml)
             SELECT '00000000000116', X'000000000000000000000000000000AB', ml FROM sizes",
        )
        .execute(&writer)
        .await
        .unwrap();
        expect(&f.entry, f.request(VALID), StatusCode::CONFLICT, "").await;
        reader.close().await;
        writer.close().await;
    }

    #[tokio::test]
    async fn choices_hold_authorization_during_lookup_and_return_empty_for_unknown() {
        use std::time::Duration;
        use tokio::time::timeout;

        let dir = tempfile::tempdir().unwrap();
        crate::storage::open(dir.path())
            .await
            .unwrap()
            .close()
            .await;
        let reader = crate::storage::open_current_read_only(dir.path())
            .await
            .unwrap();
        let f = Fixture::with_pool(CHOICES, &reader);
        // Exhaust the reader pool so the lookup cannot finish on its first poll.
        let connection = reader.acquire().await.unwrap();
        let lookup = send(&f.entry, f.request(VALID));
        tokio::pin!(lookup);
        tokio::select! {
            biased;
            response = &mut lookup => panic!("unexpected early response: {}", response.status()),
            () = std::future::ready(()) => (),
        }
        assert!(
            f.phone.sessions.try_lock().is_err(),
            "revocation could preempt lookup"
        );
        drop(connection);
        let response = timeout(Duration::from_secs(5), lookup).await.unwrap();
        assert!(f.phone.sessions.try_lock().is_ok());
        assert_eq!(
            choices_json(response).await,
            json!({"gtin14": "00000000000116", "choices": []})
        );
        reader.close().await;
    }
}
