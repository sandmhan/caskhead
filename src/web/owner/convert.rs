//! Confirmed owner-only conversion of one wish into a new sealed bottle.
use super::{Reply, Shared, entry};
use crate::{
    application::{ConversionTarget, convert_wish},
    domain::{Acquisition, BottleContents, BottleId, BottleStatus, ReleaseId, WishId},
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

pub(super) const PATH: &str = "/owner/wishlist/convert";
// Leave room for the 512-byte location fully JSON-escaped and the fixed fields.
pub(super) const BODY_LIMIT: usize = 8 * 1024;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

pub(super) fn form() -> Result<String, StatusCode> {
    Ok(
        super::acquisition::with_currency_options(include_str!("convert.html"))
            .replace("{draft}", &entry::draft::<32>()?),
    )
}

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        concat!(
            include_str!("../price.js"),
            "\n",
            include_str!("convert.js")
        ),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    csrf: String,
    confirm: bool,
    wish: String,
    draft: String,
    // Require an explicit null pair for a draft-name wish, not an omitted target.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    release: Option<String>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    revision: Option<String>,
    capacity_ml: u32,
    location: String,
    purchase_date: Option<String>,
    cost_minor: Option<String>,
    currency: Option<String>,
}

#[derive(Debug)]
struct Conversion {
    wish: WishId,
    target: ConversionTarget,
    bottle: BottleId,
    contents: BottleContents,
    acquisition: Acquisition,
}

// The shared ID parsers check hex and length but also accept uppercase.
fn lowercase(id: &str) -> Result<&str, StatusCode> {
    if id.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(INVALID);
    }
    Ok(id)
}

impl Edit {
    fn validate(self) -> Result<Conversion, StatusCode> {
        if !self.confirm || self.location.contains(['\r', '\n']) {
            return Err(INVALID);
        }
        let wish = WishId(entry::identifier(lowercase(&self.wish)?)?);
        let draft = lowercase(&self.draft)?;
        let (target, bottle) = match (self.release, self.revision) {
            (None, None) => {
                let (release, bottle) = draft.split_at_checked(32).ok_or(INVALID)?;
                (
                    ConversionTarget::New {
                        release_id: ReleaseId(entry::uuid(release)?),
                    },
                    BottleId(entry::uuid(bottle)?),
                )
            }
            (Some(release), Some(revision)) => (
                ConversionTarget::Existing {
                    release_id: ReleaseId(entry::identifier(lowercase(&release)?)?),
                    revision: entry::version(&revision)?,
                },
                BottleId(entry::uuid(draft)?),
            ),
            _ => return Err(INVALID),
        };
        let contents =
            BottleContents::new(self.capacity_ml, self.capacity_ml, BottleStatus::Sealed)
                .map_err(|_| INVALID)?;
        let acquisition = Acquisition {
            purchase_date: self.purchase_date,
            cost: entry::purchase_price(self.cost_minor, self.currency)?,
            location: (!self.location.is_empty()).then_some(self.location),
        };
        acquisition.validate().map_err(|_| INVALID)?;
        Ok(Conversion {
            wish,
            target,
            bottle,
            contents,
            acquisition,
        })
    }
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Edit| &e.csrf)?;
    let conversion = edit.validate()?;
    convert_wish(
        &pool,
        conversion.wish,
        conversion.target,
        conversion.bottle,
        conversion.contents,
        conversion.acquisition,
    )
    .await
    .map_err(entry::save_error)?;
    Ok(Redirect::to("/owner/collection").into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    // Wish and catalog IDs need lowercase hex, but need not be UUIDv4.
    const WISH: &str = "0000000000000000000000000000000a";
    const RELEASE: &str = "0000000000000000000000000000000b";
    const NEW_RELEASE: &str = "00112233445546778899aabbccddeeff";
    const BOTTLE: &str = "ffeeddccbbaa4988a766554433221100";

    fn named() -> Value {
        json!({
            "csrf": "token", "confirm": true, "wish": WISH,
            "draft": format!("{NEW_RELEASE}{BOTTLE}"), "release": null, "revision": null,
            "capacity_ml": 700, "location": "", "purchase_date": null,
            "cost_minor": null, "currency": null
        })
    }

    fn catalog() -> Value {
        let mut data = named();
        data["draft"] = json!(BOTTLE);
        data["release"] = json!(RELEASE);
        data["revision"] = json!("9007199254740993");
        data
    }

    fn validate(value: Value) -> Result<Conversion, StatusCode> {
        serde_json::from_value::<Edit>(value).unwrap().validate()
    }

    #[test]
    fn draft_name_uses_two_ids_in_order_and_starts_full_with_unknown_purchase_details() {
        let mut data = named();
        for field in ["purchase_date", "cost_minor", "currency"] {
            data.as_object_mut().unwrap().remove(field);
        }
        let saved = validate(data).unwrap();
        assert_eq!(saved.wish, WishId(entry::identifier(WISH).unwrap()));
        assert!(matches!(saved.target, ConversionTarget::New { release_id }
            if release_id == ReleaseId(entry::uuid(NEW_RELEASE).unwrap())));
        assert_eq!(saved.bottle, BottleId(entry::uuid(BOTTLE).unwrap()));
        assert_eq!(saved.contents.status(), BottleStatus::Sealed);
        assert_eq!(saved.contents.capacity_ml(), 700);
        assert_eq!(saved.contents.remaining_ml(), 700);
        assert_eq!(saved.acquisition, Acquisition::default());
    }

    #[test]
    fn catalog_keeps_reviewed_revision_and_actual_purchase_values_exact() {
        let mut data = catalog();
        data["location"] = json!(" Shelf <2> ");
        data["purchase_date"] = json!("2024-02-29");
        data["cost_minor"] = json!("0");
        data["currency"] = json!("USD");
        let saved = validate(data.clone()).unwrap();
        assert!(
            matches!(saved.target, ConversionTarget::Existing { release_id, revision }
            if release_id == ReleaseId(entry::identifier(RELEASE).unwrap())
            && revision == 9_007_199_254_740_993)
        );
        assert_eq!(saved.bottle, BottleId(entry::uuid(BOTTLE).unwrap()));
        assert_eq!(saved.acquisition.location.as_deref(), Some(" Shelf <2> "));
        assert_eq!(
            saved.acquisition.purchase_date.as_deref(),
            Some("2024-02-29")
        );
        let cost = saved.acquisition.cost.unwrap();
        assert_eq!(cost.minor, 0);
        assert_eq!(cost.currency, "USD");
        data["cost_minor"] = json!("9223372036854775807");
        assert_eq!(
            validate(data).unwrap().acquisition.cost.unwrap().minor,
            i64::MAX
        );
    }

    #[test]
    fn rejects_wrong_target_shape_bad_ids_and_inexact_revision() {
        for (base, field, value) in [
            (named(), "confirm", json!(false)),
            (named(), "wish", json!(WISH.to_ascii_uppercase())),
            (named(), "wish", json!("0000000000000000000000000000000g")),
            (named(), "wish", json!("a")),
            (named(), "draft", json!(BOTTLE)),
            (
                named(),
                "draft",
                json!(format!("{}{BOTTLE}", NEW_RELEASE.to_ascii_uppercase())),
            ),
            (
                named(),
                "draft",
                json!(format!("00112233445516778899aabbccddeeff{BOTTLE}")),
            ),
            (
                named(),
                "draft",
                json!(format!("{NEW_RELEASE}ffeeddccbbaa49884766554433221100")),
            ),
            (
                named(),
                "draft",
                json!(format!("{}é{BOTTLE}", "a".repeat(31))),
            ),
            (named(), "release", json!(RELEASE)),
            (named(), "revision", json!("1")),
            (catalog(), "draft", named()["draft"].clone()),
            (catalog(), "draft", json!(BOTTLE.to_ascii_uppercase())),
            (catalog(), "release", json!(RELEASE.to_ascii_uppercase())),
            (catalog(), "release", Value::Null),
            (catalog(), "revision", Value::Null),
            (catalog(), "revision", json!("01")),
            (catalog(), "revision", json!("0")),
            (catalog(), "revision", json!("9223372036854775808")),
        ] {
            let mut data = base;
            data[field] = value;
            assert_eq!(validate(data).unwrap_err(), INVALID, "{field}");
        }
    }

    #[test]
    fn rejects_invalid_actual_purchase_fields() {
        for (field, value) in [
            ("capacity_ml", json!(0)),
            ("location", json!(" ")),
            ("location", json!("Shelf\nTwo")),
            ("location", json!("Shelf\rTwo")),
            ("location", json!("Shelf\u{0000}Two")),
            ("location", json!("é".repeat(257))),
            ("purchase_date", json!("2023-02-29")),
            ("purchase_date", json!("")),
            ("cost_minor", json!("0")),
            ("currency", json!("USD")),
        ] {
            let mut data = named();
            data[field] = value;
            assert_eq!(validate(data).unwrap_err(), INVALID, "{field}");
        }
        for (amount, currency) in [
            ("01", "USD"),
            ("-1", "USD"),
            ("+1", "USD"),
            ("9223372036854775808", "USD"),
            ("0", "usd"),
        ] {
            let mut data = named();
            data["cost_minor"] = json!(amount);
            data["currency"] = json!(currency);
            assert_eq!(validate(data).unwrap_err(), INVALID);
        }
    }

    #[test]
    fn rejects_malformed_fields_and_client_supplied_wish_or_bottle_metadata() {
        for (field, value) in [
            ("confirm", json!("true")),
            ("wish", Value::Null),
            ("revision", json!(1)),
            ("capacity_ml", json!(4294967296_u64)),
            ("cost_minor", json!(0)),
            ("name", json!("Other rye")),
            ("target_minor", json!("100")),
            ("notes", json!("Private wish")),
            ("status", json!("opened")),
            ("remaining_ml", json!(500)),
        ] {
            let mut data = named();
            data[field] = value;
            assert!(serde_json::from_value::<Edit>(data).is_err(), "{field}");
        }
        for field in [
            "confirm",
            "wish",
            "release",
            "revision",
            "location",
            "capacity_ml",
        ] {
            let mut data = named();
            data.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Edit>(data).is_err(), "{field}");
        }
        let mut data = named().to_string();
        data.pop();
        data.push_str(r#", "release": null}"#);
        assert!(serde_json::from_str::<Edit>(&data).is_err());
    }
}
