//! Entry-side pairing. The owner endpoints belong on a separate listener.
use super::{
    lan_address::LanAddress,
    phone_response::{pairing_response, protect, refusal},
};
use crate::application::phone_credentials::PhoneSessions;
use axum::{
    Router,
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
    Router::new()
        .route("/mobile", get(asset))
        .route("/mobile-pair.js", get(asset))
        .route("/pair/redeem", post(redeem))
        .with_state(Phone { address, sessions })
}

async fn asset(State(phone): State<Phone>, request: Request) -> Response {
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
        "/mobile" => {
            let mut page = protect(Html(include_str!("mobile-pair.html")).into_response());
            // Only this public page needs a local script and same-origin fetch.
            page.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
                "default-src 'none'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; form-action 'none'; base-uri 'none'",
            ));
            page
        }
        "/mobile-pair.js" => protect(
            (
                [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                include_str!("mobile-pair.js"),
            )
                .into_response(),
        ),
        _ => refusal(StatusCode::NOT_FOUND),
    }
}

async fn redeem(State(phone): State<Phone>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    if parts.uri.authority().is_some() || parts.uri.query().is_some() {
        return refusal(StatusCode::BAD_REQUEST);
    }
    if !phone.address.matches_mutation(&parts.headers) {
        return refusal(StatusCode::FORBIDDEN);
    }
    let Some(&ConnectInfo(peer)) = parts.extensions.get::<ConnectInfo<SocketAddr>>() else {
        return refusal(StatusCode::FORBIDDEN);
    };
    let mut types = parts.headers.get_all(header::CONTENT_TYPE).iter();
    if !types.next().is_some_and(|value| value == "text/plain")
        || types.next().is_some()
        || parts.headers.contains_key(header::CONTENT_ENCODING)
    {
        return refusal(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }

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
