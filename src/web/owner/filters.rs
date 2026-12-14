//! Session-only filters: keep search terms out of browser history and URLs.
use super::{Reply, Shared, authenticate, collection::text};
use crate::domain::{BottleStatus, CollectionQuery, CollectionSort};
use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect},
};
use constant_time_eq::constant_time_eq;
use serde::Deserialize;
use std::time::Instant;

pub(super) const PATH: &str = "/owner/filters";

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("filters.js"),
    )
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Form {
    Reset {
        csrf: String,
        clear: bool,
    },
    Apply {
        csrf: String,
        search: String,
        kind: String,
        location: String,
        tag: String,
        status: String,
        sort: String,
        archived: bool,
    },
}

fn optional(value: String) -> Option<String> {
    (!value.is_empty()).then_some(value)
}

impl Form {
    fn query(self, expected: &str) -> Result<CollectionQuery, StatusCode> {
        let (Self::Reset { csrf, .. } | Self::Apply { csrf, .. }) = &self;
        if !constant_time_eq(csrf.as_bytes(), expected.as_bytes()) {
            return Err(StatusCode::FORBIDDEN);
        }
        let invalid = StatusCode::UNPROCESSABLE_ENTITY;
        let Self::Apply {
            search,
            kind,
            location,
            tag,
            status,
            sort,
            archived,
            ..
        } = self
        else {
            return match self {
                Self::Reset { clear: true, .. } => Ok(CollectionQuery::default()),
                _ => Err(invalid),
            };
        };
        // Single-line inputs must round-trip exactly in the rendered form.
        if [&search, &kind, &location, &tag]
            .iter()
            .any(|s| s.contains(['\r', '\n']))
        {
            return Err(invalid);
        }
        let query = CollectionQuery {
            search,
            kind: optional(kind),
            location: optional(location),
            tag: optional(tag),
            status: match status.as_str() {
                "" => None,
                "opened" => Some(BottleStatus::Opened),
                "sealed" => Some(BottleStatus::Sealed),
                "finished" => Some(BottleStatus::Finished),
                _ => return Err(invalid),
            },
            sort: match sort.as_str() {
                "name" => CollectionSort::Name,
                "newest" => CollectionSort::PurchaseNewest,
                "remaining" => CollectionSort::RemainingLeast,
                _ => return Err(invalid),
            },
            include_archived: archived,
            ..Default::default()
        };
        query.validate().map_err(|_| invalid)?;
        Ok(query)
    }
}

pub(super) async fn apply(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Reply {
    let mut access = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let now = Instant::now();
    let owner = authenticate(&mut access, &headers, now)?;
    let form: Form = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    owner.filters = form.query(&owner.csrf)?;
    // Even a reset invalidates export controls in other tabs.
    owner.filter_version += 1;
    owner.last = now;
    Ok(Redirect::to("/owner/collection").into_response())
}

fn input(value: &str) -> String {
    text(value).replace('"', "&quot;")
}

fn selected(on: bool) -> &'static str {
    if on { " selected" } else { "" }
}

fn checked(on: bool) -> &'static str {
    if on { " checked" } else { "" }
}

pub(super) fn controls(query: &CollectionQuery, csrf: &str) -> String {
    format!(
        r#"<form method="post" action="/owner/filters" autocomplete="off">
<input type="hidden" name="csrf" value="{csrf}">
<fieldset><legend>Filter and sort</legend>
<div class="fields">
<label>Search name or brand<input id="filter-search" name="search" type="search" data-max-bytes="512" value="{}"></label>
<label>Type<input id="filter-kind" name="kind" data-max-bytes="512" value="{}"></label>
<label>Location<input id="filter-location" name="location" data-max-bytes="512" value="{}"></label>
<label>Tag<input id="filter-tag" name="tag" data-max-bytes="64" value="{}"></label>
<label>Status<select name="status">
<option value=""{}>Any status</option><option value="sealed"{}>Sealed</option>
<option value="opened"{}>Opened</option><option value="finished"{}>Finished</option></select></label>
</div>
<fieldset class="sort"><legend>Sort by</legend>
<label><input type="radio" name="sort" value="name"{}> Release name</label>
<label><input type="radio" name="sort" value="newest"{}> Newest purchase</label>
<label><input type="radio" name="sort" value="remaining"{}> Least remaining</label>
</fieldset>
<label class="archive"><input type="checkbox" name="archived"{}> Include archived bottles</label>
<button type="submit">Apply filters</button> <button type="submit" name="clear" formnovalidate>Clear filters</button>
<p id="filter-error" role="alert"></p></fieldset></form>"#,
        input(&query.search),
        input(query.kind.as_deref().unwrap_or_default()),
        input(query.location.as_deref().unwrap_or_default()),
        input(query.tag.as_deref().unwrap_or_default()),
        selected(query.status.is_none()),
        selected(query.status == Some(BottleStatus::Sealed)),
        selected(query.status == Some(BottleStatus::Opened)),
        selected(query.status == Some(BottleStatus::Finished)),
        checked(query.sort == CollectionSort::Name),
        checked(query.sort == CollectionSort::PurchaseNewest),
        checked(query.sort == CollectionSort::RemainingLeast),
        checked(query.include_archived)
    )
}
