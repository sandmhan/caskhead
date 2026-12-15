//! Confirmed native-owner scoring and irreversible reveal of a saved flight.
use super::{Reply, Shared, entry};
use crate::{
    application::flights::{FlightError, reveal_flight, score_flight},
    domain::{FLIGHT_SLOTS, FlightId, Rating},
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

pub(super) const PATH: &str = "/owner/flights/change";
pub(super) const BODY_LIMIT: usize = 4096;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

#[derive(Deserialize)]
struct Edit {
    csrf: String,
    confirm: bool,
    flight: String,
    revision: String,
    // The selected variant must consume every remaining field, including nulls.
    #[serde(flatten)]
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Score { slot: i64, rating: String },
    Clear { slot: i64 },
    // An empty struct still rejects fields; a unit variant could ignore them.
    Reveal {},
}

#[derive(Debug, PartialEq, Eq)]
enum Change {
    Score(usize, Option<Rating>),
    Reveal,
}

fn ordinal(slot: i64) -> Result<usize, StatusCode> {
    let slot = usize::try_from(slot).map_err(|_| INVALID)?;
    if !(1..=*FLIGHT_SLOTS.end()).contains(&slot) {
        return Err(INVALID);
    }
    Ok(slot)
}

impl Edit {
    fn validate(self) -> Result<(FlightId, i64, Change), StatusCode> {
        if !self.confirm || self.flight.bytes().any(|b| b.is_ascii_uppercase()) {
            return Err(INVALID);
        }
        let id = FlightId(entry::identifier(&self.flight)?);
        let revision = entry::version(&self.revision)?;
        let change = match self.action {
            Action::Score { slot, rating } => Change::Score(
                ordinal(slot)?,
                Some(rating.parse::<Rating>().map_err(|_| INVALID)?),
            ),
            Action::Clear { slot } => Change::Score(ordinal(slot)?, None),
            Action::Reveal {} => Change::Reveal,
        };
        Ok((id, revision, change))
    }
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Edit| &e.csrf)?;
    let (id, revision, change) = edit.validate()?;
    match change {
        Change::Score(slot, rating) => score_flight(&pool, id, revision, slot, rating).await,
        Change::Reveal => reveal_flight(&pool, id, revision).await,
    }
    .map_err(save_error)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

fn save_error(error: FlightError) -> StatusCode {
    match error {
        FlightError::Conflict => StatusCode::CONFLICT,
        FlightError::Missing => StatusCode::NOT_FOUND,
        FlightError::InvalidSlot => INVALID,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLIGHT: &str = "000102030405060708090a0b0c0d0e0f";

    fn payload(action_fields: &str) -> String {
        format!(
            r#"{{"csrf":"token","confirm":true,"flight":"{FLIGHT}","revision":"9007199254740993",{action_fields}}}"#
        )
    }

    fn validate(body: &str) -> Result<(FlightId, i64, Change), StatusCode> {
        serde_json::from_str::<Edit>(body)
            .map_err(|_| StatusCode::BAD_REQUEST)?
            .validate()
    }

    #[test]
    fn accepts_each_confirmed_action_without_rounding_or_conflating_zero_with_clear() {
        for (fields, expected) in [
            (
                r#""action":"score","slot":1,"rating":"0.0""#,
                Change::Score(1, Some(Rating::from_tenths(0).unwrap())),
            ),
            (
                r#""action":"score","slot":24,"rating":"10.0""#,
                Change::Score(24, Some(Rating::from_tenths(100).unwrap())),
            ),
            (r#""slot":1,"action":"clear""#, Change::Score(1, None)),
            (r#""action":"reveal""#, Change::Reveal),
        ] {
            let body = payload(fields);
            let (id, revision, change) = validate(&body)
                .unwrap_or_else(|status| panic!("valid payload rejected with {status}: {body}"));
            assert_eq!(id.0, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
            assert_eq!(revision, 9_007_199_254_740_993);
            assert_eq!(change, expected);
        }
        let max =
            payload(r#""action":"reveal""#).replace("9007199254740993", "9223372036854775807");
        assert_eq!(validate(&max).unwrap().1, i64::MAX);
    }

    #[test]
    fn rejects_malformed_and_non_exact_json_shapes() {
        for fields in [
            r#""action":"score","slot":1"#,
            r#""action":"score","rating":"0.0""#,
            r#""action":"score","slot":1,"rating":null"#,
            r#""action":"score","slot":1,"rating":0.0"#,
            r#""action":"score","slot":1.0,"rating":"0.0""#,
            r#""action":"score","slot":"1","rating":"0.0""#,
            r#""action":"score","slot":1,"slot":2,"rating":"0.0""#,
            r#""action":"clear""#,
            r#""action":"clear","slot":null"#,
            r#""action":"clear","slot":1,"rating":null"#,
            r#""action":"clear","slot":1,"rating":"9.0""#,
            r#""action":"reveal","slot":null"#,
            r#""action":"reveal","slot":1"#,
            r#""action":"reveal","rating":null"#,
            r#""action":"reveal","extra":null"#,
            r#""action":"reveal","action":"reveal""#,
            r#""action":"reveal","csrf":"second""#,
            r#""action":"reveal","revision":"2""#,
            r#""action":"reset""#,
            r#""action":null"#,
            r#""slot":1"#,
        ] {
            let body = payload(fields);
            assert!(
                matches!(validate(&body), Err(StatusCode::BAD_REQUEST)),
                "{body}"
            );
        }
        let reveal = payload(r#""action":"reveal""#);
        for (field, replacement) in [
            (r#""csrf":"token","#, ""),
            (r#""csrf":"token""#, r#""csrf":null"#),
            (r#""confirm":true"#, r#""confirm":"true""#),
            (
                r#""revision":"9007199254740993""#,
                r#""revision":9007199254740993"#,
            ),
            (r#""revision":"9007199254740993""#, r#""revision":null"#),
        ] {
            let body = reveal.replace(field, replacement);
            assert!(
                matches!(validate(&body), Err(StatusCode::BAD_REQUEST)),
                "{body}"
            );
        }
        for body in ["[]", "null", "{"] {
            assert!(
                matches!(validate(body), Err(StatusCode::BAD_REQUEST)),
                "{body}"
            );
        }
    }

    #[test]
    fn rejects_invalid_values_before_application() {
        let reveal = payload(r#""action":"reveal""#);
        for body in [
            reveal.replace("true", "false"),
            reveal.replace(FLIGHT, &FLIGHT.to_uppercase()),
            reveal.replace(FLIGHT, "000102030405060708090a0b0c0d0e0g"),
            reveal.replace(FLIGHT, "00"),
        ] {
            assert!(matches!(validate(&body), Err(INVALID)), "{body}");
        }
        for revision in ["0", "-1", "01", "+1", " 1", "9223372036854775808"] {
            let body = reveal.replace("9007199254740993", revision);
            assert!(matches!(validate(&body), Err(INVALID)), "{body}");
        }
        for slot in [-1, 0, 25, i64::MAX] {
            let body = payload(&format!(r#""action":"clear","slot":{slot}"#));
            assert!(matches!(validate(&body), Err(INVALID)), "{body}");
        }
        for rating in ["10.1", "7.50", "7e0", "-0.1", " 5.0", ""] {
            let body = payload(&format!(r#""action":"score","slot":1,"rating":"{rating}""#));
            assert!(matches!(validate(&body), Err(INVALID)), "{body}");
        }
    }

    #[test]
    fn maps_application_errors_without_reflecting_flight_data() {
        for (error, expected) in [
            (FlightError::Conflict, StatusCode::CONFLICT),
            (FlightError::Missing, StatusCode::NOT_FOUND),
            (FlightError::InvalidSlot, INVALID),
            (FlightError::Storage, StatusCode::INTERNAL_SERVER_ERROR),
        ] {
            assert_eq!(save_error(error), expected);
        }
    }
}
