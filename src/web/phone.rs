//! Entry-side pairing. The owner endpoints belong on a separate listener.
use super::{
    lan_address::LanAddress,
    phone_entry,
    phone_response::{pairing_response, protect, refusal},
};
use crate::application::phone_credentials::PhoneSessions;
use axum::{
    Extension, Router,
    body::to_bytes,
    extract::{ConnectInfo, Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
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

/// Opt into the `/mobile` entry form and `POST /bottles` in addition to
/// [`phone_router`] pairing. A paired
/// phone may create a new release with one sealed bottle, not edit or list
/// the collection. Share the session lock with the loopback owner controls.
/// This library adapter does not open a listener.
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
    pairing_routes(true)
        .route("/bottles", post(create).layer(Extension(pool.clone())))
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
    let status = phone_entry::save(
        &phone.address,
        &phone.sessions,
        &pool,
        &parts.headers,
        &body,
    )
    .await;
    protect(status.into_response())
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
