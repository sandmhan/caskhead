//! Confirmed owner-only creation of a sealed bottle on a new or selected release.
//! Purchase fields belong to the new bottle; omitted or null values are unknown.
use super::{Reply, Shared, acquisition, authenticate};
use crate::{
    application::{InventoryError, create_bottle_at_revision, create_release_with_bottle},
    domain::{
        Acquisition, BottleContents, BottleId, BottleStatus, Price, ReleaseDetails, ReleaseId,
    },
};
use axum::{
    Extension,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Redirect},
};
use constant_time_eq::constant_time_eq;
use serde::Deserialize;
use sqlx::SqlitePool;
use std::time::Instant;

pub(super) const PATH: &str = "/owner/new";
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        concat!(include_str!("../price.js"), "\n", include_str!("entry.js")),
    )
}

// One UUIDv4 per new record, allocated before review, not on POST.
// Primary keys enforce at-most-once creation even across restarts.
pub(super) fn draft<const N: usize>() -> Result<String, StatusCode> {
    let mut ids = [0; N];
    getrandom::fill(&mut ids).map_err(|_| INTERNAL)?;
    for id in ids.as_chunks_mut::<16>().0 {
        id[6] = (id[6] & 0x0f) | 0x40;
        id[8] = (id[8] & 0x3f) | 0x80;
    }
    Ok(ids.iter().map(|b| format!("{b:02x}")).collect())
}

// Decimal text avoids rounding a 64-bit revision in the browser.
pub(super) fn version(revision: &str) -> Result<i64, StatusCode> {
    let value = revision.parse::<i64>().map_err(|_| INVALID)?;
    if value < 1 || value.to_string() != revision {
        return Err(INVALID);
    }
    Ok(value)
}

pub(super) fn identifier(hex: &str) -> Result<[u8; 16], StatusCode> {
    if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(INVALID);
    }
    let mut id = [0; 16];
    for (i, byte) in id.iter_mut().enumerate() {
        let pair = hex.get(i * 2..i * 2 + 2).ok_or(INVALID)?;
        *byte = u8::from_str_radix(pair, 16).map_err(|_| INVALID)?;
    }
    Ok(id)
}

pub(super) fn uuid(hex: &str) -> Result<[u8; 16], StatusCode> {
    let id = identifier(hex)?;
    if id[6] >> 4 != 4 || id[8] >> 6 != 2 {
        return Err(INVALID);
    }
    Ok(id)
}

pub(super) fn render_form(template: &str, csrf: &str, draft: &str) -> String {
    acquisition::with_currency_options(template)
        .replace("{csrf}", csrf)
        .replace("{draft}", draft)
}

// Private pages share the settings link, including editors inside the
// collection's templates. Match the complete link, never a user-entered label.
pub(super) fn editor_links(html: String, desktop: bool) -> String {
    if desktop {
        html.replace(
            r#"<a href="/owner">Owner session</a>"#,
            r#"<a href="/owner">Desktop settings</a>"#,
        )
    } else {
        html
    }
}

// Read the form token and navigation mode together at the final session check.
pub(super) fn page_session(
    state: &Shared,
    headers: &HeaderMap,
) -> Result<(String, bool), StatusCode> {
    let mut access = state.lock().map_err(|_| INTERNAL)?;
    let desktop = matches!(*access, super::Access::Desktop { .. });
    let now = Instant::now();
    let owner = authenticate(&mut access, headers, now)?;
    owner.last = now;
    Ok((owner.csrf.clone(), desktop))
}

pub(super) async fn form(State(state): State<Shared>, headers: HeaderMap) -> Reply {
    let (csrf, desktop) = page_session(&state, &headers)?;
    let html = render_form(include_str!("entry.html"), &csrf, &draft::<32>()?)
        .replace("{draft_links_mode}", super::draft_links_mode(desktop))
        .replace("{draft_links}", super::DRAFT_LINKS_TEMPLATE);
    Ok(Html(editor_links(html, desktop)).into_response())
}

#[derive(Deserialize)]
struct Entry {
    csrf: String,
    draft: String,
    confirm: bool,
    capacity_ml: u32,
    location: String,
    purchase_date: Option<String>,
    cost_minor: Option<String>,
    currency: Option<String>,
    // Each variant must consume all remaining fields, never a mixture.
    #[serde(flatten)]
    target: Target,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Target {
    New { name: String, brand: String },
    Existing { release: String, revision: String },
}

pub(super) fn purchase_price(
    cost_minor: Option<String>,
    currency: Option<String>,
) -> Result<Option<Price>, StatusCode> {
    match (cost_minor, currency) {
        (None, None) => Ok(None),
        (Some(amount), Some(currency)) => {
            let minor = amount.parse::<i64>().map_err(|_| INVALID)?;
            // Compare the spelling as well as the value, including canonical zero.
            if minor < 0 || minor.to_string() != amount {
                return Err(INVALID);
            }
            Ok(Some(Price { minor, currency }))
        }
        _ => Err(INVALID),
    }
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let entry = owner_json(&state, &headers, &body, |e: &Entry| &e.csrf)?;
    if !entry.confirm || entry.location.contains(['\r', '\n']) {
        return Err(INVALID);
    }
    let acquisition = Acquisition {
        purchase_date: entry.purchase_date,
        cost: purchase_price(entry.cost_minor, entry.currency)?,
        location: (!entry.location.is_empty()).then_some(entry.location),
    };
    acquisition.validate().map_err(|_| INVALID)?;
    let contents = BottleContents::new(entry.capacity_ml, entry.capacity_ml, BottleStatus::Sealed)
        .map_err(|_| INVALID)?;
    match entry.target {
        Target::New { name, brand } => {
            if name.contains(['\r', '\n']) || brand.contains(['\r', '\n']) {
                return Err(INVALID);
            }
            let (release, bottle) = entry.draft.split_at_checked(32).ok_or(INVALID)?;
            let release = ReleaseId(uuid(release)?);
            let bottle = BottleId(uuid(bottle)?);
            let details = ReleaseDetails {
                name,
                brand: (!brand.is_empty()).then_some(brand),
                ..Default::default()
            };
            create_release_with_bottle(&pool, release, &details, bottle, contents, acquisition)
                .await
        }
        Target::Existing { release, revision } => {
            let bottle = BottleId(uuid(&entry.draft)?);
            let release = ReleaseId(identifier(&release)?);
            create_bottle_at_revision(
                &pool,
                bottle,
                release,
                version(&revision)?,
                contents,
                acquisition,
            )
            .await
        }
    }
    .map_err(save_error)?;
    Ok(Redirect::to("/owner/collection").into_response())
}

pub(super) fn owner_json<T: serde::de::DeserializeOwned>(
    state: &Shared,
    headers: &HeaderMap,
    body: &[u8],
    csrf: impl FnOnce(&T) -> &str,
) -> Result<T, StatusCode> {
    let mut access = state.lock().map_err(|_| INTERNAL)?;
    let now = Instant::now();
    let owner = authenticate(&mut access, headers, now)?;
    // Serde also accepts positional arrays for structs. Require named fields.
    if !body.trim_ascii_start().starts_with(b"{") {
        return Err(StatusCode::BAD_REQUEST);
    }
    let value = serde_json::from_slice(body).map_err(|_| StatusCode::BAD_REQUEST)?;
    if !constant_time_eq(csrf(&value).as_bytes(), owner.csrf.as_bytes()) {
        return Err(StatusCode::FORBIDDEN);
    }
    owner.last = now;
    Ok(value)
}

pub(super) fn save_error(error: InventoryError) -> StatusCode {
    match error {
        InventoryError::Conflict | InventoryError::Archived => StatusCode::CONFLICT,
        InventoryError::Missing => StatusCode::NOT_FOUND,
        InventoryError::Invalid(_) | InventoryError::Contents(_) => INVALID,
        _ => INTERNAL,
    }
}
