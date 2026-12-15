//! Confirmed owner-only creation of a dated tasting for one bottle.
use super::{Reply, Shared, entry};
use crate::{
    application::add_tasting_at_revision,
    domain::{BottleId, TastingDraft, TastingId, TastingNote},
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

pub(super) const PATH: &str = "/owner/tastings";
// Four 16 KiB observations plus 32 × 64-byte tags, at up to six JSON
// escape bytes per UTF-8 byte, plus identifiers, rating and framing.
pub(super) const BODY_LIMIT: usize = 400 * 1024;
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("tasting.js"),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    csrf: String,
    confirm: bool,
    draft: String,
    bottle: String,
    revision: String,
    date: String,
    rating: Option<String>,
    nose: Option<String>,
    palate: Option<String>,
    finish: Option<String>,
    notes: Option<String>,
    tags: Vec<String>,
}

impl Edit {
    fn validate(self) -> Result<(TastingId, TastingNote, i64), StatusCode> {
        if !self.confirm {
            return Err(INVALID);
        }
        let id = TastingId(entry::uuid(&self.draft)?);
        let bottle = BottleId(entry::identifier(&self.bottle)?);
        let revision = entry::version(&self.revision)?;
        let note = TastingDraft {
            date: self.date,
            rating: self
                .rating
                .map(|rating| rating.parse())
                .transpose()
                .map_err(|_| INVALID)?,
            nose: self.nose,
            palate: self.palate,
            finish: self.finish,
            notes: self.notes,
            tags: self.tags,
        }
        .for_bottle(bottle)
        .map_err(|_| INVALID)?;
        Ok((id, note, revision))
    }
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let edit = entry::owner_json(&state, &headers, &body, |e: &Edit| &e.csrf)?;
    let (id, note, revision) = edit.validate()?;
    add_tasting_at_revision(&pool, id, note, revision)
        .await
        .map_err(entry::save_error)?;
    Ok(Redirect::to("/owner/collection").into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn valid() -> Value {
        json!({
            "csrf": "token", "confirm": true,
            "draft": "00112233445546778899aabbccddeeff",
            "bottle": "11223344556677889900aabbccddeeff", "revision": "1",
            "date": "2024-02-29", "rating": "0", "nose": null,
            "palate": null, "finish": null, "notes": null, "tags": [" Smoke "]
        })
    }

    fn validate(value: Value) -> Result<(TastingId, TastingNote, i64), StatusCode> {
        serde_json::from_value::<Edit>(value).unwrap().validate()
    }

    #[test]
    fn validates_tasting_and_preserves_missing_values_and_zero_rating() {
        let (id, note, revision) = validate(valid()).unwrap();
        assert_eq!(
            id.0,
            entry::uuid("00112233445546778899aabbccddeeff").unwrap()
        );
        assert_eq!(
            note.bottle_id().0,
            entry::identifier("11223344556677889900aabbccddeeff").unwrap()
        );
        assert_eq!(revision, 1);
        assert_eq!(note.details().rating.unwrap().tenths(), 0);
        assert_eq!(note.details().nose, None);
        assert_eq!(note.details().tags, ["smoke"]);
        let mut data = valid();
        data["rating"] = Value::Null;
        assert_eq!(validate(data).unwrap().1.details().rating, None);
    }

    #[test]
    fn rejects_unconfirmed_invalid_identifiers_revision_and_domain_values() {
        for (field, value) in [
            ("confirm", json!(false)),
            ("draft", json!("00112233445516778899aabbccddeeff")),
            ("draft", json!("00112233445546774899aabbccddeeff")),
            ("bottle", json!("bad")),
            ("revision", json!("01")),
            ("revision", json!("0")),
            ("date", json!("2023-02-29")),
            ("rating", json!("10.1")),
            ("rating", json!("7.50")),
            ("nose", json!(" ")),
            ("tags", json!([" "])),
        ] {
            let mut data = valid();
            data[field] = value;
            assert_eq!(validate(data).unwrap_err(), INVALID, "{field}");
        }
    }

    #[test]
    fn requires_named_strictly_typed_fields_and_rejects_extra_fields() {
        for (field, value) in [
            ("confirm", json!("true")),
            ("draft", json!(null)),
            ("revision", json!(1)),
            ("rating", json!(7.5)),
            ("nose", json!(false)),
            ("tags", json!("smoke")),
            ("tags", json!([1])),
            ("extra", json!(true)),
        ] {
            let mut data = valid();
            data[field] = value;
            assert!(serde_json::from_value::<Edit>(data).is_err(), "{field}");
        }
        let mut data = valid();
        data.as_object_mut().unwrap().remove("tags");
        assert!(serde_json::from_value::<Edit>(data).is_err());
    }
}
