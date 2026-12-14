//! Entry-side pairing. The owner endpoints belong on a separate listener.
use super::{
    lan_address::LanAddress,
    phone_entry,
    phone_response::{pairing_response, protect, refusal},
};
use crate::{
    application::phone_credentials::PhoneSessions,
    domain::{Barcode, Symbology},
};
use axum::{
    Extension, Router,
    body::to_bytes,
    extract::{ConnectInfo, Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use std::{net::SocketAddr, sync::Arc};
use tokio::sync::Mutex;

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
    pairing_routes(false).with_state(Phone { address, sessions })
}

/// Opt into the `/mobile` entry form and the entry API in addition to
/// [`phone_router`] pairing. A paired phone may create a new release with one
/// sealed bottle (`POST /bottles`) or confirm a sealed bottle for an exact,
/// reviewed barcode choice (`POST /bottles/mapped`, API only). Neither route
/// lets the phone edit or list the catalog. Share the session lock with the
/// loopback owner controls. No listener is opened.
///
/// `/scan` uses the bottle route's target, Host, Origin, JSON, phone cookie
/// and CSRF controls. Send at most 256 bytes with exactly two string fields,
/// e.g. `{"format":"EAN_8","digits":"00000116"}`. The format must be one of
/// `UPC_A`, `UPC_E`, `EAN_8` or `EAN_13`. After authorization (403 on denial),
/// malformed JSON or shape returns 400, and an invalid format or code returns
/// 422. Success returns 200, plain text containing only the 14-digit GTIN key,
/// with `Cache-Control: no-store`. There is no catalog lookup or persistence.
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
    let purchase = post(create).layer(Extension(pool.clone()));
    pairing_routes(true)
        .route("/bottles", purchase.clone())
        .route("/bottles/mapped", purchase)
        .route("/scan", post(manual_scan))
        .with_state(Phone { address, sessions })
}

fn pairing_routes(entry: bool) -> Router<Phone> {
    let assets = get(move |state, request| asset(state, request, entry));
    let router = Router::new()
        .route("/mobile", assets.clone())
        .route("/mobile-pair.js", assets.clone())
        .route("/pair/redeem", post(redeem));
    if entry {
        router
            .route("/mobile-entry.js", assets.clone())
            .route("/mobile-entry.css", assets)
    } else {
        router
    }
}

fn mobile_page(entry: bool) -> Response {
    let template = include_str!("mobile-pair.html");
    let (html, policy) = if entry {
        let html = template
            .replace("<!--entry-assets-->", r#"<link rel="stylesheet" href="/mobile-entry.css"><script defer src="/mobile-entry.js"></script>"#)
            .replace("<!--entry-form-->", include_str!("mobile-entry.html"));
        (
            html,
            "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; form-action 'none'; base-uri 'none'",
        )
    } else {
        (
            template.to_owned(),
            "default-src 'none'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; form-action 'none'; base-uri 'none'",
        )
    };
    let mut page = protect(Html(html).into_response());
    page.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(policy),
    );
    page
}

async fn asset(State(phone): State<Phone>, request: Request, entry: bool) -> Response {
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
        "/mobile" => mobile_page(entry),
        "/mobile-pair.js" => script(include_str!("mobile-pair.js")),
        "/mobile-entry.js" if entry => script(include_str!("mobile-entry.js")),
        "/mobile-entry.css" if entry => protect(
            (
                [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                include_str!("mobile-entry.css"),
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManualCode {
    format: String,
    digits: String,
}

async fn manual_scan(State(phone): State<Phone>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    if let Err(status) = check_post(&phone, &parts, "application/json") {
        return refusal(status);
    }
    let Ok(body) = to_bytes(body, 256).await else {
        return refusal(StatusCode::PAYLOAD_TOO_LARGE);
    };
    // Authorize after receiving the body so a slow client cannot hold the
    // session lock, and before disclosing anything about the submitted code.
    let mut sessions = phone.sessions.lock().await;
    if !phone
        .address
        .authorize_entry_write(&parts.headers, &mut sessions)
    {
        return refusal(StatusCode::FORBIDDEN);
    }
    // Serde's derived struct deserializer also accepts positional arrays.
    if !body.trim_ascii_start().starts_with(b"{") {
        return refusal(StatusCode::BAD_REQUEST);
    }
    let Ok(code) = serde_json::from_slice::<ManualCode>(&body) else {
        return refusal(StatusCode::BAD_REQUEST);
    };
    let symbology = match code.format.as_str() {
        "UPC_A" => Symbology::UpcA,
        "UPC_E" => Symbology::UpcE,
        "EAN_8" => Symbology::Ean8,
        "EAN_13" => Symbology::Ean13,
        _ => return refusal(StatusCode::UNPROCESSABLE_ENTITY),
    };
    match Barcode::new(symbology, &code.digits) {
        Ok(barcode) => protect(barcode.gtin14().to_owned().into_response()),
        Err(_) => refusal(StatusCode::UNPROCESSABLE_ENTITY),
    }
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

    const VALID: &str = r#"{"format":"EAN_8","digits":"00000116"}"#;

    struct Fixture {
        entry: Router,
        pairing_only: Router,
        phone: Phone,
        cookie: HeaderValue,
        csrf: HeaderValue,
    }

    impl Fixture {
        async fn paired() -> Self {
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
            let pool = sqlx::sqlite::SqlitePoolOptions::new()
                .connect_lazy("sqlite::memory:")
                .unwrap();
            // Barcode validation works without any usable database.
            pool.close().await;
            Self {
                entry: phone_router_with_entry(address.clone(), sessions.clone(), &pool),
                pairing_only: phone_router(address.clone(), sessions.clone()),
                phone: Phone { address, sessions },
                cookie,
                csrf,
            }
        }

        fn request(&self, body: impl Into<Body>) -> Request {
            Request::post("/scan")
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

    async fn expect(router: &Router, request: Request, status: StatusCode, body: &str) {
        let response = send(router, request).await;
        assert_eq!(response.status(), status);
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
        if status == StatusCode::OK {
            assert_eq!(headers[header::CONTENT_TYPE], "text/plain; charset=utf-8");
        }
        let actual = to_bytes(response.into_body(), 14).await.unwrap();
        assert_eq!(&actual[..], body.as_bytes());
    }

    #[tokio::test]
    async fn returns_only_the_gtin_on_the_opt_in_post_route() {
        let f = Fixture::paired().await;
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
        let f = Fixture::paired().await;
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
        expect(
            &f.entry,
            f.request(limit.clone()),
            StatusCode::OK,
            "00000000000116",
        )
        .await;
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
        let f = Fixture::paired().await;
        for target in ["/scan?x=1", "http://192.168.1.10:8080/scan"] {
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
}
