//! Fetch private purchase details only for the selected bottle revision.
use super::{Reply, Shared, entry, recheck, target, target_revision};
use crate::{
    application::{BottleChange, bottle, change_bottle},
    domain::{Acquisition, BottleId, Price},
};
use axum::{
    Extension,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect},
};
use serde::Deserialize;
use sqlx::SqlitePool;

pub(super) const PATH: &str = "/owner/acquisition";

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        concat!(
            include_str!("../price.js"),
            "\n",
            include_str!("acquisition.js")
        ),
    )
}

pub(super) fn form() -> String {
    with_currency_options(include_str!("acquisition.html"))
}

pub(super) fn with_currency_options(template: &str) -> String {
    let options: String = Acquisition::currencies()
        .map(|code| format!("<option>{}</option>", super::collection::text(code)))
        .collect();
    template.replace("{currencies}", &options)
}

pub(super) async fn current(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
) -> Reply {
    let id = target(&state, &headers)?;
    let revision = target_revision(&headers)?;
    let result = bottle(&pool, id).await;
    recheck(&state, &headers)?;
    let selected = result.map_err(entry::save_error)?;
    if selected.archived || selected.revision != revision {
        return Err(StatusCode::CONFLICT);
    }
    let details = selected.acquisition;
    // Never round an i64 through a browser Number; unknown is distinct from 0.
    let (amount, currency) = details
        .cost
        .map(|price| (price.minor.to_string(), price.currency))
        .unwrap_or_default();
    let json = serde_json::json!({
        "purchase_date": details.purchase_date.unwrap_or_default(),
        "cost_minor": amount,
        "currency": currency,
        "location": details.location.unwrap_or_default(),
    });
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        json.to_string(),
    )
        .into_response())
}

// Require every field. An omitted field must not silently erase stored data.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    csrf: String,
    confirm: bool,
    bottle: String,
    revision: String,
    purchase_date: String,
    cost_minor: String,
    currency: String,
    location: String,
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Edit| &e.csrf)?;
    let invalid = StatusCode::UNPROCESSABLE_ENTITY;
    if !edit.confirm {
        return Err(invalid);
    }
    let cost = if edit.cost_minor.is_empty() && edit.currency.is_empty() {
        None
    } else {
        let minor = edit.cost_minor.parse::<i64>().map_err(|_| invalid)?;
        if minor.to_string() != edit.cost_minor {
            return Err(invalid);
        }
        Some(Price {
            minor,
            currency: edit.currency,
        })
    };
    let details = Acquisition {
        purchase_date: (!edit.purchase_date.is_empty()).then_some(edit.purchase_date),
        cost,
        location: (!edit.location.is_empty()).then_some(edit.location),
    };
    change_bottle(
        &pool,
        BottleId(entry::identifier(&edit.bottle)?),
        entry::version(&edit.revision)?,
        BottleChange::Acquisition(details),
    )
    .await
    .map_err(entry::save_error)?;
    Ok(Redirect::to("/owner/collection").into_response())
}
