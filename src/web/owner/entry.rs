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
#[cfg(feature = "ocr")]
pub(super) const LABEL_SCAN: &str = "/owner/new/ocr";
#[cfg(feature = "ocr")]
pub(super) const LABEL_SAVE: &str = "/owner/new/label";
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

pub(super) async fn form(
    State(state): State<Shared>,
    #[cfg(feature = "ocr")] engine: Option<Extension<crate::media::ocr::Tesseract>>,
    headers: HeaderMap,
) -> Reply {
    let (csrf, desktop) = page_session(&state, &headers)?;
    let (label_script, label_panel) = ("", "");
    #[cfg(feature = "ocr")]
    let (label_script, label_panel) = if engine.is_some() {
        (
            r#"<script defer src="/owner/label.js"></script>"#,
            include_str!("label.html"),
        )
    } else {
        (label_script, label_panel)
    };
    let html = render_form(include_str!("entry.html"), &csrf, &draft::<32>()?)
        .replace("{label_script}", label_script)
        .replace("{label_panel}", label_panel)
        .replace("{draft_links_mode}", super::draft_links_mode(desktop))
        .replace("{draft_links}", super::DRAFT_LINKS_TEMPLATE)
        .replace("{christmas_strip}", super::CHRISTMAS_STRIP);
    Ok(Html(editor_links(html, desktop)).into_response())
}

#[derive(Deserialize)]
struct Entry {
    csrf: String,
    draft: String,
    confirm: bool,
    capacity_ml: u32,
    #[cfg(feature = "ocr")]
    thumbnail_png: Option<String>,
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
    New {
        name: String,
        brand: String,
        kind: Option<String>,
        age_years: Option<u16>,
        abv_bp: Option<u16>,
        batch: Option<String>,
        release_year: Option<u16>,
        mash_bill: Option<String>,
        cask: Option<String>,
    },
    Existing {
        release: String,
        revision: String,
    },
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
    save_entry(
        &state,
        &pool,
        &headers,
        &body,
        #[cfg(feature = "ocr")]
        None,
    )
    .await
}

async fn save_entry(
    state: &Shared,
    pool: &SqlitePool,
    headers: &HeaderMap,
    body: &[u8],
    #[cfg(feature = "ocr")] thumbnail: Option<&crate::media::PhotoProcessor>,
) -> Reply {
    let entry = owner_json(state, headers, body, |e: &Entry| &e.csrf)?;
    #[cfg(feature = "ocr")]
    if thumbnail.is_some() != entry.thumbnail_png.is_some()
        || (thumbnail.is_some() && !matches!(entry.target, Target::New { .. }))
    {
        return Err(INVALID);
    }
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
        Target::New {
            name,
            brand,
            kind,
            age_years,
            abv_bp,
            batch,
            release_year,
            mash_bill,
            cask,
        } => {
            if name.contains(['\r', '\n'])
                || brand.contains(['\r', '\n'])
                || [&kind, &batch, &mash_bill, &cask]
                    .into_iter()
                    .flatten()
                    .any(|s| s.chars().any(char::is_control))
            {
                return Err(INVALID);
            }
            let (release, bottle) = entry.draft.split_at_checked(32).ok_or(INVALID)?;
            let release = ReleaseId(uuid(release)?);
            let bottle = BottleId(uuid(bottle)?);
            let details = ReleaseDetails {
                name,
                brand: (!brand.is_empty()).then_some(brand),
                kind,
                age_years,
                abv_bp,
                batch,
                release_year,
                mash_bill,
                cask,
                ..Default::default()
            };
            #[cfg(feature = "ocr")]
            if let (Some(processor), Some(encoded)) = (thumbnail, entry.thumbnail_png) {
                details.validate().map_err(|_| INVALID)?;
                let photo = crate::web::label::prepare_attachment(processor, &encoded).await;
                super::authorize_read(state, headers)?;
                crate::application::create_release_with_bottle_photo(
                    pool,
                    release,
                    &details,
                    bottle,
                    contents,
                    acquisition,
                    photo?,
                )
                .await
                .map_err(save_error)?;
                return Ok(Redirect::to("/owner/collection").into_response());
            }
            create_release_with_bottle(pool, release, &details, bottle, contents, acquisition).await
        }
        Target::Existing { release, revision } => {
            let bottle = BottleId(uuid(&entry.draft)?);
            let release = ReleaseId(identifier(&release)?);
            create_bottle_at_revision(
                pool,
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

#[cfg(feature = "ocr")]
pub(super) async fn save_scanned(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    Extension(transfers): Extension<crate::web::MediaTransfers>,
    request: axum::extract::Request,
) -> Reply {
    let (parts, body) = request.into_parts();
    super::authorize_read(&state, &parts.headers)?;
    let slot = transfers
        .try_lock()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let body = axum::body::to_bytes(body, crate::web::label::CONFIRM_LIMIT).await;
    super::authorize_read(&state, &parts.headers)?;
    let body = body.map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    save_entry(&state, &pool, &parts.headers, &body, Some(&slot)).await
}

#[cfg(feature = "ocr")]
pub(super) async fn scan_label(
    State(state): State<Shared>,
    Extension(transfers): Extension<crate::web::MediaTransfers>,
    Extension(engine): Extension<crate::media::ocr::Tesseract>,
    request: axum::extract::Request,
) -> Reply {
    use crate::web::{label, phone::read_photo_upload};
    let (parts, body) = request.into_parts();
    let headers = &parts.headers;
    super::authorize_read(&state, headers)?;
    let slot = transfers
        .try_lock()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let input = read_photo_upload(headers, body).await;
    super::authorize_read(&state, headers)?;
    let photo = slot.prepare(input?).await;
    super::authorize_read(&state, headers)?;
    let photo = photo.map_err(label::photo_status)?;
    let thumbnail = slot.label_thumbnail(&photo).await;
    super::authorize_read(&state, headers)?;
    let thumbnail = thumbnail.map_err(label::photo_status)?;
    let review = engine.read(&photo).await;
    super::authorize_read(&state, headers)?;
    label::response(&review.map_err(label::ocr_status)?, &thumbnail)
}

#[cfg(feature = "ocr")]
pub(super) async fn label_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        concat!(
            include_str!("../mobile-jpeg.js"),
            "\n",
            include_str!("../mobile-convert.js"),
            "\n",
            include_str!("../label-review.js")
        ),
    )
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
