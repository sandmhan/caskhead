//! Native HTTP transport with separate desktop and opt-in phone routers.

#[cfg(feature = "ocr")]
mod label;
pub mod lan_address;
mod listener;
mod owner;

fn candidate() -> bool {
    // The old `candidate` value remains an alias for the compiled default.
    // Only the explicit, temporary `legacy` switch disables the redesign.
    cfg!(feature = "owner-ui") && std::env::var("CASKHEAD_UI").as_deref() != Ok("legacy")
}
mod phone;
mod phone_entry;
mod phone_headers;
mod phone_response;
mod pwa;
pub use listener::serve;
pub use owner::{owner_router, owner_router_with_pairing};
#[cfg(feature = "ocr")]
pub use phone::phone_router_with_ocr;
pub use phone::{phone_router, phone_router_with_entry};

#[cfg(feature = "ocr")]
use crate::media::ocr::Tesseract;
use crate::{application::phone_credentials::PhoneSessions, media::PhotoProcessor};
use axum::{
    Router,
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use std::{io, net::Ipv4Addr, sync::Arc};
use tokio::{net::TcpListener, sync::Mutex};

type MediaTransfers = Arc<Mutex<PhotoProcessor>>;

/// Construct the native desktop and phone entry routers as a pair, sharing
/// pairing state and a single media transfer/processing slot. Serve the first
/// on IPv4 loopback only and the second only on the opted-in private address.
///
/// ```no_run
/// # fn example(pool: &sqlx::SqlitePool) -> std::io::Result<()> {
/// use caskhead::web::{lan_address::LanAddress, paired_routers};
/// let address = LanAddress::parse("192.168.1.10", 8081).unwrap();
/// let (desktop, mobile) = paired_routers(8080, address, pool)?;
/// # Ok(()) }
/// ```
pub fn paired_routers(
    desktop_port: u16,
    address: lan_address::LanAddress,
    pool: &sqlx::SqlitePool,
) -> io::Result<(Router, Router)> {
    build_paired_routers(desktop_port, address, pool, phone::build_entry)
}

/// Like [`paired_routers`], with `POST /ocr` only on the phone router.
/// Desktop photos, phone PNG scans and label OCR share media admission.
#[cfg(feature = "ocr")]
pub fn paired_routers_with_ocr(
    desktop_port: u16,
    address: lan_address::LanAddress,
    pool: &sqlx::SqlitePool,
    engine: Tesseract,
) -> io::Result<(Router, Router)> {
    build_paired_routers(
        desktop_port,
        address,
        pool,
        |address, sessions, pool, transfers| {
            phone::build_entry_with_ocr(address, sessions, pool, transfers, engine)
        },
    )
}

fn build_paired_routers(
    desktop_port: u16,
    address: lan_address::LanAddress,
    pool: &sqlx::SqlitePool,
    build_phone: impl FnOnce(
        lan_address::LanAddress,
        Arc<Mutex<PhoneSessions>>,
        &sqlx::SqlitePool,
        MediaTransfers,
    ) -> Router,
) -> io::Result<(Router, Router)> {
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let transfers = MediaTransfers::default();
    let desktop = owner::build_owner(
        desktop_port,
        pool,
        Some(sessions.clone()),
        transfers.clone(),
    )?;
    let mobile = build_phone(address, sessions, pool, transfers);
    Ok((desktop, mobile))
}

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
