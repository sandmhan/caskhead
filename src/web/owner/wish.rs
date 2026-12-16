//! Confirmed owner-only creation of an inert wishlist entry.
use super::{Reply, Shared, entry};
use crate::{
    application::add_wish_at_revision,
    domain::{ReleaseId, WishId, WishPriority, WishTarget, WishlistDraft},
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

pub(super) const PATH: &str = "/owner/wishlist";
// 49 KiB of bounded text, at most six JSON bytes per UTF-8 byte, plus framing.
pub(super) const BODY_LIMIT: usize = 320 * 1024;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

pub(super) fn form() -> String {
    super::acquisition::with_currency_options(include_str!("wish.html"))
}

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        concat!(include_str!("../price.js"), "\n", include_str!("wish.js")),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    csrf: String,
    confirm: bool,
    draft: String,
    release: Option<String>,
    revision: Option<String>,
    name: Option<String>,
    priority: String,
    target_minor: Option<String>,
    currency: Option<String>,
    rarity: Option<String>,
    date: Option<String>,
    notes: Option<String>,
    links: Vec<String>,
}

fn lowercase_id(value: &str) -> Result<(), StatusCode> {
    if value.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(INVALID);
    }
    Ok(())
}

impl Edit {
    fn validate(self) -> Result<(WishId, WishlistDraft, Option<i64>), StatusCode> {
        if !self.confirm {
            return Err(INVALID);
        }
        lowercase_id(&self.draft)?;
        let id = WishId(entry::uuid(&self.draft)?);
        let (target, revision) = match (self.name, self.release, self.revision) {
            (Some(name), None, None) => (WishTarget::DraftName(name), None),
            (None, Some(release), Some(revision)) => {
                lowercase_id(&release)?;
                (
                    WishTarget::Release(ReleaseId(entry::identifier(&release)?)),
                    Some(entry::version(&revision)?),
                )
            }
            _ => return Err(INVALID),
        };
        let priority = match self.priority.as_str() {
            "low" => WishPriority::Low,
            "normal" => WishPriority::Normal,
            "high" => WishPriority::High,
            _ => return Err(INVALID),
        };
        let draft = WishlistDraft {
            target,
            priority,
            target_price: entry::purchase_price(self.target_minor, self.currency)?,
            rarity: self.rarity,
            date: self.date,
            notes: self.notes,
            links: self.links,
        };
        draft.validate().map_err(|_| INVALID)?;
        Ok((id, draft, revision))
    }
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Edit| &e.csrf)?;
    let (id, draft, revision) = edit.validate()?;
    add_wish_at_revision(&pool, id, draft, revision)
        .await
        .map_err(entry::save_error)?;
    Ok(Redirect::to("/owner/collection").into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn named() -> Value {
        json!({"csrf":"token", "confirm":true,
            "draft":"00112233445546778899aabbccddeeff",
            "release":null, "revision":null, "name":"Sample rye", "priority":"normal",
            "target_minor":null, "currency":null, "rarity":null, "date":null,
            "notes":null, "links":["https://example.test/a", "https://example.test/a"]})
    }

    fn validate(value: Value) -> Result<(WishId, WishlistDraft, Option<i64>), StatusCode> {
        serde_json::from_value::<Edit>(value).unwrap().validate()
    }

    #[test]
    fn accepts_named_and_release_targets_and_preserves_optional_values() {
        let (_, draft, revision) = validate(named()).unwrap();
        assert_eq!(draft.target, WishTarget::DraftName("Sample rye".into()));
        assert_eq!(revision, None);
        assert_eq!(draft.target_price, None);
        assert_eq!(
            draft.links,
            ["https://example.test/a", "https://example.test/a"]
        );
        let mut value = named();
        value["name"] = Value::Null;
        value["release"] = json!("11223344556677889900aabbccddeeff");
        value["revision"] = json!("42");
        value["target_minor"] = json!("0");
        value["currency"] = json!("USD");
        let (_, draft, revision) = validate(value).unwrap();
        assert_eq!(
            draft.target,
            WishTarget::Release(ReleaseId(
                entry::identifier("11223344556677889900aabbccddeeff").unwrap()
            ))
        );
        assert_eq!(revision, Some(42));
        assert_eq!(draft.target_price.unwrap().minor, 0);
        for (value, expected) in [("low", WishPriority::Low), ("high", WishPriority::High)] {
            let mut data = named();
            data["priority"] = json!(value);
            assert_eq!(validate(data).unwrap().1.priority, expected);
        }
    }

    #[test]
    fn rejects_invalid_fields_and_ambiguous_targets() {
        for (field, value) in [
            ("confirm", json!(false)),
            ("draft", json!("00112233445516778899aabbccddeeff")),
            ("draft", json!("00112233445546778899AABBCCDDEEFF")),
            ("name", Value::Null),
            ("name", json!(" ")),
            ("release", json!("11223344556677889900aabbccddeeff")),
            ("revision", json!("1")),
            ("priority", json!("urgent")),
            ("target_minor", json!("0")),
            ("currency", json!("USD")),
            ("rarity", json!(" ")),
            ("date", json!("2023-02-29")),
            ("notes", json!("\u{0000}")),
            ("links", json!(["javascript:alert(1)"])),
        ] {
            let mut data = named();
            data[field] = value;
            assert_eq!(validate(data).unwrap_err(), INVALID, "{field}");
        }
        for amount in ["01", "-1", "+1", "9223372036854775808"] {
            let mut data = named();
            data["target_minor"] = json!(amount);
            data["currency"] = json!("USD");
            assert_eq!(validate(data).unwrap_err(), INVALID);
        }
        let mut data = named();
        data["name"] = Value::Null;
        data["release"] = json!("11223344556677889900aabbccddeeff");
        assert_eq!(validate(data).unwrap_err(), INVALID);
        for (release, revision) in [
            ("11223344556677889900AABBCCDDEEFF", "1"),
            ("bad", "1"),
            ("11223344556677889900aabbccddeeff", "01"),
            ("11223344556677889900aabbccddeeff", "0"),
        ] {
            let mut data = named();
            data["name"] = Value::Null;
            data["release"] = json!(release);
            data["revision"] = json!(revision);
            assert_eq!(validate(data).unwrap_err(), INVALID);
        }
    }

    #[test]
    fn rejects_wrong_json_types_and_unknown_fields() {
        for (field, value) in [
            ("confirm", json!("true")),
            ("draft", json!(null)),
            ("revision", json!(1)),
            ("target_minor", json!(0)),
            ("links", json!([1])),
            ("links", json!("https://example.test")),
            ("extra", json!(true)),
        ] {
            let mut data = named();
            data[field] = value;
            assert!(serde_json::from_value::<Edit>(data).is_err(), "{field}");
        }
        let mut data = named();
        data.as_object_mut().unwrap().remove("links");
        assert!(serde_json::from_value::<Edit>(data).is_err());
    }
}
