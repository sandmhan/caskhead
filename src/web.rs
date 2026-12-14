//! Loopback HTTP transport and phone request policies. No LAN listener.

pub mod lan_address;
mod listener;
mod owner;
mod phone;
mod phone_entry;
mod phone_headers;
mod phone_response;
pub use listener::serve;
pub use owner::{owner_router, owner_router_with_pairing};
pub use phone::{phone_router, phone_router_with_entry};

use axum::{
    Router,
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use std::{io, net::Ipv4Addr};
use tokio::net::TcpListener;

/// Bind IPv4 loopback only. Port zero requests a free port for tests.
pub async fn bind(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await
}

/// Routes for the given listener port.
pub fn router(port: u16) -> Router {
    let mut allowed = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if port == 80 {
        allowed.extend(["127.0.0.1".to_owned(), "localhost".to_owned()]);
    }
    Router::new().route(
        "/healthz",
        get(move |headers: HeaderMap| async move {
            let mut hosts = headers.get_all(header::HOST).iter();
            let valid = hosts.next().is_some_and(|value| {
                allowed
                    .iter()
                    .any(|host| value.as_bytes().eq_ignore_ascii_case(host.as_bytes()))
            });
            if !valid || hosts.next().is_some() {
                return StatusCode::BAD_REQUEST.into_response();
            }
            ([(header::CACHE_CONTROL, "no-store")], "ok\n").into_response()
        }),
    )
}
