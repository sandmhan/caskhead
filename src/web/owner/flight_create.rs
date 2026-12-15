//! Confirmed owner-only creation of a saved blind flight.
use super::{Reply, Shared, entry};
use crate::{
    application::flights::{FlightError, create_flight},
    domain::{CollectionQuery, FlightId},
};
use axum::{
    Extension,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use serde::Deserialize;
use sqlx::SqlitePool;

pub(super) const BODY_LIMIT: usize = 16 * 1024;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    csrf: String,
    confirm: bool,
    draft: String,
    count: usize,
    search: String,
    kind: Option<String>,
    location: Option<String>,
    tag: Option<String>,
}

impl Edit {
    fn validate(self) -> Result<(FlightId, CollectionQuery, usize), StatusCode> {
        if !self.confirm || self.draft.bytes().any(|b| b.is_ascii_uppercase()) {
            return Err(INVALID);
        }
        let id = FlightId(entry::uuid(&self.draft)?);
        if !crate::domain::FLIGHT_SLOTS.contains(&self.count) {
            return Err(INVALID);
        }
        let filters = CollectionQuery {
            search: self.search,
            kind: self.kind,
            location: self.location,
            tag: self.tag,
            ..Default::default()
        };
        filters.validate_filters().map_err(|_| INVALID)?;
        Ok((id, filters, self.count))
    }
}

fn flight_error(error: FlightError) -> StatusCode {
    match error {
        FlightError::NotEnough
        | FlightError::TooMany
        | FlightError::InvalidFilter(_)
        | FlightError::InvalidCount => INVALID,
        FlightError::Conflict => StatusCode::CONFLICT,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Edit| &e.csrf)?;
    let (id, filters, count) = edit.validate()?;
    create_flight(&pool, id, &filters, count)
        .await
        .map_err(flight_error)?;
    // Never return the private assignments in a creation response.
    Ok(StatusCode::CREATED.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn request() -> Value {
        json!({"csrf":"token", "confirm":true,
            "draft":"00112233445546778899aabbccddeeff", "count":2,
            "search":"", "kind":null, "location":null, "tag":null})
    }

    fn validate(
        value: Value,
    ) -> Result<(crate::domain::FlightId, CollectionQuery, usize), StatusCode> {
        serde_json::from_value::<Edit>(value).unwrap().validate()
    }

    #[test]
    fn accepts_defaults_and_preserves_filters() {
        let (_, filters, count) = validate(request()).unwrap();
        assert_eq!(filters, CollectionQuery::default());
        assert_eq!(count, 2);
        let mut data = request();
        data["count"] = json!(24);
        data["search"] = json!("Rye");
        data["kind"] = json!("Bourbon");
        data["location"] = json!("Shelf");
        data["tag"] = json!("Favorite");
        let (_, filters, count) = validate(data).unwrap();
        assert_eq!(count, 24);
        assert_eq!(filters.search, "Rye");
        assert_eq!(filters.kind.as_deref(), Some("Bourbon"));
        assert_eq!(filters.location.as_deref(), Some("Shelf"));
        assert_eq!(filters.tag.as_deref(), Some("Favorite"));
    }

    #[test]
    fn rejects_unconfirmed_unsafe_drafts_counts_and_blank_filters() {
        for (field, value) in [
            ("confirm", json!(false)),
            ("draft", json!("00112233445546778899AABBCCDDEEFF")),
            ("draft", json!("00112233445516778899aabbccddeeff")),
            ("draft", json!("00112233445546770899aabbccddeeff")),
            ("draft", json!("../unsafe")),
            ("count", json!(1)),
            ("count", json!(25)),
            ("search", json!(" ")),
            ("kind", json!("")),
            ("location", json!(" ")),
            ("tag", json!("")),
            ("tag", json!("x".repeat(65))),
        ] {
            let mut data = request();
            data[field] = value;
            assert_eq!(validate(data).err(), Some(INVALID), "{field}");
        }
    }

    #[test]
    fn rejects_extra_fields_and_wrong_json_shapes() {
        for (field, value) in [
            ("extra", json!(true)),
            ("confirm", json!("true")),
            ("draft", json!(null)),
            ("count", json!(-1)),
            ("count", json!(2.5)),
            ("search", json!(null)),
            ("kind", json!(3)),
        ] {
            let mut data = request();
            data[field] = value;
            assert!(serde_json::from_value::<Edit>(data).is_err(), "{field}");
        }
        let mut data = request();
        data.as_object_mut().unwrap().remove("search");
        assert!(serde_json::from_value::<Edit>(data).is_err());
    }

    #[test]
    fn rejects_duplicate_fields_in_raw_json() {
        // Value would collapse duplicate keys before Edit could reject them.
        let valid = request().to_string();
        for duplicate in [r#""confirm":true"#, r#""kind":null"#] {
            let body = format!("{{{duplicate},{}", &valid[1..]);
            assert!(serde_json::from_str::<Edit>(&body).is_err(), "{duplicate}");
        }
    }

    #[test]
    fn maps_errors_without_exposing_details() {
        use crate::application::flights::FlightError;
        for error in [
            FlightError::NotEnough,
            FlightError::TooMany,
            FlightError::InvalidFilter("tag"),
            FlightError::InvalidCount,
        ] {
            assert_eq!(flight_error(error), INVALID);
        }
        assert_eq!(flight_error(FlightError::Conflict), StatusCode::CONFLICT);
        assert_eq!(
            flight_error(FlightError::Storage),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(
            flight_error(FlightError::Entropy),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }
}
