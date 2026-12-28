//! Fixed public assets only. Each listener admits its own paths and applies its guards.
use axum::{
    http::header,
    response::{IntoResponse, Response},
};

pub(super) const SMALL: &[u8] = include_bytes!("pwa/icon-180.png");
pub(super) const MEDIUM: &[u8] = include_bytes!("pwa/icon-192.png");
pub(super) const LARGE: &[u8] = include_bytes!("pwa/icon-512.png");

pub(super) fn icon(bytes: &'static [u8]) -> Response {
    ([(header::CONTENT_TYPE, "image/png")], bytes).into_response()
}

pub(super) fn manifest(json: &'static str) -> Response {
    ([(header::CONTENT_TYPE, "application/manifest+json")], json).into_response()
}
