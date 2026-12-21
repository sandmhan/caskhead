//! Phone-only confirmed entry of a sealed bottle for a new release or a reviewed barcode choice.
use super::lan_address::LanAddress;
use crate::{
    application::{
        InventoryError, create_mapped_bottle, create_release_with_bottle,
        phone_credentials::PhoneSessions,
    },
    domain::{
        Acquisition, Barcode, Bottle, BottleContents, BottleId, BottleStatus, Price,
        ReleaseDetails, ReleaseId, Symbology,
        catalog_matches::{CatalogChoice, CatalogMapping},
    },
};
use axum::http::{HeaderMap, StatusCode};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Number;
use sqlx::SqlitePool;
use std::{num::NonZeroU32, sync::Arc};
use tokio::sync::{Mutex, OwnedMutexGuard};

pub(super) const MAX_BODY: usize = 12 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    draft: String,
    confirm: bool,
    name: String,
    brand: String,
    // Non-numbers are malformed; numbers with invalid values are rejected after parsing.
    age_years: Option<Number>,
    abv_bp: Option<Number>,
    capacity_ml: u32,
    #[cfg(feature = "ocr")]
    thumbnail_png: Option<String>,
    purchase_date: Option<String>,
    location: String,
    cost_minor: Option<String>,
    currency: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MappedEntry {
    draft: String,
    confirm: bool,
    release: String,
    revision: String,
    format: String,
    digits: String,
    // Non-numbers are malformed; numbers outside the positive u32 range are invalid.
    package_ml: Number,
    purchase_date: Option<String>,
    location: String,
    cost_minor: Option<String>,
    currency: Option<String>,
}

fn identifier(hex: &str) -> Option<[u8; 16]> {
    if hex.len() != 32
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let mut id = [0; 16];
    for (i, byte) in id.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(id)
}

fn uuid(hex: &str) -> Option<[u8; 16]> {
    let id = identifier(hex)?;
    (id[6] >> 4 == 4 && id[8] >> 6 == 2).then_some(id)
}

fn revision(text: &str) -> Option<i64> {
    let value: i64 = text.parse().ok()?;
    (value > 0 && value.to_string() == text).then_some(value)
}

fn parse_entry<T: DeserializeOwned>(body: &[u8], limit: usize) -> Result<T, StatusCode> {
    if body.len() > limit {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    // Serde also accepts positional arrays for structs. Require named fields.
    if !body.trim_ascii_start().starts_with(b"{") {
        return Err(StatusCode::BAD_REQUEST);
    }
    serde_json::from_slice(body).map_err(|_| StatusCode::BAD_REQUEST)
}

fn optional_u16(number: Option<Number>) -> Result<Option<u16>, StatusCode> {
    number
        .map(|value| {
            value
                .as_u64()
                .and_then(|integer| u16::try_from(integer).ok())
                .ok_or(StatusCode::UNPROCESSABLE_ENTITY)
        })
        .transpose()
}

fn acquisition(
    purchase_date: Option<String>,
    location: String,
    cost_minor: Option<String>,
    currency: Option<String>,
) -> Result<Acquisition, StatusCode> {
    const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
    let cost = match (cost_minor, currency) {
        (None, None) => None,
        (Some(amount), Some(currency)) => {
            let minor = amount.parse::<i64>().map_err(|_| INVALID)?;
            if minor.to_string() != amount {
                return Err(INVALID);
            }
            Some(Price { minor, currency })
        }
        _ => return Err(INVALID),
    };
    let acquisition = Acquisition {
        purchase_date,
        cost,
        location: (!location.is_empty()).then_some(location),
    };
    acquisition.validate().map_err(|_| INVALID)?;
    Ok(acquisition)
}

/// Save a confirmed manual entry. `age_years` is a JSON integer in 0..=65535
/// and `abv_bp` is a JSON integer in 0..=10000 (4625 means 46.25% ABV).
/// Omitted or null values stay unknown; zero is stored as zero.
/// `purchase_date` is a Gregorian YYYY-MM-DD string, or omitted/null for unknown.
/// Invalid date strings return 422; mistyped or duplicate fields return 400.
/// For cost, send both strings: canonical nonnegative i64 `cost_minor` (to
/// preserve precision) and a supported uppercase `currency` code. Omit the
/// pair or send nulls for unknown cost. Zero is stored as zero. The caller
/// must enforce the route, request framing, media type and response policy.
pub(super) async fn save(
    address: &LanAddress,
    sessions: &Arc<Mutex<PhoneSessions>>,
    pool: &SqlitePool,
    headers: &HeaderMap,
    body: &[u8],
) -> StatusCode {
    save_entry(
        address,
        sessions,
        pool,
        headers,
        body,
        #[cfg(feature = "ocr")]
        None,
    )
    .await
}

pub(super) async fn save_entry(
    address: &LanAddress,
    sessions: &Arc<Mutex<PhoneSessions>>,
    pool: &SqlitePool,
    headers: &HeaderMap,
    body: &[u8],
    #[cfg(feature = "ocr")] thumbnail: Option<&crate::media::PhotoProcessor>,
) -> StatusCode {
    let limit = MAX_BODY;
    #[cfg(feature = "ocr")]
    let limit = if thumbnail.is_some() {
        super::label::CONFIRM_LIMIT
    } else {
        limit
    };
    let entry: Entry = match parse_entry(body, limit) {
        Ok(entry) => entry,
        Err(status) => return status,
    };
    if !entry.confirm
        || entry.name.contains(['\r', '\n'])
        || entry.brand.contains(['\r', '\n'])
        || entry.location.contains(['\r', '\n'])
    {
        return StatusCode::UNPROCESSABLE_ENTITY;
    }
    let Some((release, bottle)) = entry.draft.split_at_checked(32) else {
        return StatusCode::UNPROCESSABLE_ENTITY;
    };
    let (Some(release), Some(bottle)) = (uuid(release), uuid(bottle)) else {
        return StatusCode::UNPROCESSABLE_ENTITY;
    };
    let Ok(contents) =
        BottleContents::new(entry.capacity_ml, entry.capacity_ml, BottleStatus::Sealed)
    else {
        return StatusCode::UNPROCESSABLE_ENTITY;
    };
    let (Ok(age_years), Ok(abv_bp)) = (optional_u16(entry.age_years), optional_u16(entry.abv_bp))
    else {
        return StatusCode::UNPROCESSABLE_ENTITY;
    };
    let details = ReleaseDetails {
        name: entry.name,
        brand: (!entry.brand.is_empty()).then_some(entry.brand),
        age_years,
        abv_bp,
        ..Default::default()
    };
    if details.validate().is_err() {
        return StatusCode::UNPROCESSABLE_ENTITY;
    }
    let acquisition = match acquisition(
        entry.purchase_date,
        entry.location,
        entry.cost_minor,
        entry.currency,
    ) {
        Ok(acquisition) => acquisition,
        Err(status) => return status,
    };
    #[cfg(feature = "ocr")]
    let photo = match (thumbnail, entry.thumbnail_png.as_deref()) {
        (Some(processor), Some(encoded)) => super::label::prepare_attachment(processor, encoded)
            .await
            .map(Some),
        (None, None) => Ok(None),
        _ => return StatusCode::UNPROCESSABLE_ENTITY,
    };
    // Recheck after thumbnail decoding, before exposing its result or starting a write.
    let sessions = match admit(address, sessions, headers).await {
        Ok(sessions) => sessions,
        Err(status) => return status,
    };
    #[cfg(feature = "ocr")]
    let photo = match photo {
        Ok(photo) => photo,
        Err(status) => return status,
    };
    let pool = pool.clone();
    commit_admitted(sessions, async move {
        #[cfg(feature = "ocr")]
        if let Some(photo) = photo {
            let result = crate::application::create_release_with_bottle_photo(
                &pool,
                ReleaseId(release),
                &details,
                BottleId(bottle),
                contents,
                acquisition,
                photo,
            )
            .await;
            return save_status(result, StatusCode::NOT_FOUND);
        }
        let result = create_release_with_bottle(
            &pool,
            ReleaseId(release),
            &details,
            BottleId(bottle),
            contents,
            acquisition,
        )
        .await;
        save_status(result, StatusCode::NOT_FOUND)
    })
    .await
}

fn mapped_entry(body: &[u8]) -> Result<(BottleId, CatalogMapping, i64, Acquisition), StatusCode> {
    const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
    let entry: MappedEntry = parse_entry(body, MAX_BODY)?;
    if !entry.confirm || entry.location.contains(['\r', '\n']) {
        return Err(INVALID);
    }
    let id = BottleId(uuid(&entry.draft).ok_or(INVALID)?);
    let release_id = ReleaseId(identifier(&entry.release).ok_or(INVALID)?);
    let revision = revision(&entry.revision).ok_or(INVALID)?;
    let symbology = match entry.format.as_str() {
        "UPC_A" => Symbology::UpcA,
        "UPC_E" => Symbology::UpcE,
        "EAN_8" => Symbology::Ean8,
        "EAN_13" => Symbology::Ean13,
        _ => return Err(INVALID),
    };
    let barcode = Barcode::new(symbology, &entry.digits).map_err(|_| INVALID)?;
    let package_ml = entry
        .package_ml
        .as_u64()
        .and_then(|ml| u32::try_from(ml).ok())
        .and_then(NonZeroU32::new)
        .ok_or(INVALID)?;
    let acquisition = acquisition(
        entry.purchase_date,
        entry.location,
        entry.cost_minor,
        entry.currency,
    )?;
    let choice = CatalogChoice {
        release_id,
        package_ml,
    };
    Ok((
        id,
        CatalogMapping { barcode, choice },
        revision,
        acquisition,
    ))
}

/// Confirm one sealed purchase for the exact reviewed barcode, release, size
/// and release revision. Date and cost follow the same rules as for [`save`], as do
/// request and response controls. Neither the catalog nor its mappings are edited.
pub(super) async fn save_mapped(
    address: &LanAddress,
    sessions: &Arc<Mutex<PhoneSessions>>,
    pool: &SqlitePool,
    headers: &HeaderMap,
    body: &[u8],
) -> StatusCode {
    // The router has already read the bounded body. Authorize before parsing
    // it, and keep this same guard through any resulting database write.
    let sessions = match admit(address, sessions, headers).await {
        Ok(sessions) => sessions,
        Err(status) => return status,
    };
    let (id, mapping, revision, acquisition) = match mapped_entry(body) {
        Ok(entry) => entry,
        Err(status) => return status,
    };
    let pool = pool.clone();
    commit_admitted(sessions, async move {
        let result = create_mapped_bottle(&pool, id, &mapping, revision, acquisition).await;
        save_status(result, StatusCode::CONFLICT)
    })
    .await
}

async fn admit(
    address: &LanAddress,
    sessions: &Arc<Mutex<PhoneSessions>>,
    headers: &HeaderMap,
) -> Result<OwnedMutexGuard<PhoneSessions>, StatusCode> {
    let mut sessions = Arc::clone(sessions).lock_owned().await;
    if !address.authorize_entry_write(headers, &mut sessions) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(sessions)
}

async fn commit_admitted(
    sessions: OwnedMutexGuard<PhoneSessions>,
    write: impl Future<Output = StatusCode> + Send + 'static,
) -> StatusCode {
    // Revocation and replacement pairing must wait for this write. A request
    // timeout or disconnect must not release the
    // guard while SQLite's worker can still commit. Dropping the join handle
    // detaches this single writer; no other save can enter until it finishes.
    tokio::spawn(async move {
        let _guard = sessions;
        write.await
    })
    .await
    .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
}

fn save_status(result: Result<Bottle, InventoryError>, missing: StatusCode) -> StatusCode {
    match result {
        Ok(_) => StatusCode::CREATED,
        Err(InventoryError::Conflict | InventoryError::Archived) => StatusCode::CONFLICT,
        Err(InventoryError::Missing) => missing,
        Err(InventoryError::Invalid(_) | InventoryError::Contents(_)) => {
            StatusCode::UNPROCESSABLE_ENTITY
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::header;

    const BODY: &[u8] = br#"{"draft":"0000000000004000800000000000000100000000000040008000000000000002","confirm":true,"name":"Synthetic rye","brand":"Example","capacity_ml":700,"location":"Shelf"}"#;
    const MAPPED: &str = r#"{"draft":"00000000000040008000000000000002","confirm":true,"release":"00112233445566778899aabbccddeeff","revision":"9007199254740993","format":"EAN_8","digits":"00000116","package_ml":750,"location":"Shelf"}"#;
    const BOTTLE_DRAFT: &str = "00000000000040008000000000000002";
    const REVIEWED_RELEASE: &str = "00112233445566778899aabbccddeeff";
    const OTHER_RELEASE: &str = "11112233445566778899aabbccddeeff";

    async fn fixture() -> (
        tempfile::TempDir,
        SqlitePool,
        LanAddress,
        Arc<Mutex<PhoneSessions>>,
        HeaderMap,
    ) {
        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        let address = LanAddress::parse("192.168.1.2", 8080).unwrap();
        let mut sessions = PhoneSessions::default();
        let headers = pair(&address, &mut sessions);
        (dir, pool, address, Arc::new(Mutex::new(sessions)), headers)
    }

    fn pair(address: &LanAddress, sessions: &mut PhoneSessions) -> HeaderMap {
        let pin = sessions.challenge().unwrap();
        let creds = sessions
            .redeem("192.168.1.3".parse().unwrap(), pin.digits())
            .unwrap();
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, address.host().parse().unwrap());
        headers.insert(header::ORIGIN, address.origin().parse().unwrap());
        headers.insert(
            header::COOKIE,
            format!("caskhead_phone={}", hex(creds.token()))
                .parse()
                .unwrap(),
        );
        headers.insert("x-caskhead-csrf", hex(creds.csrf()).parse().unwrap());
        headers
    }

    async fn counts(pool: &SqlitePool) -> (i64, i64) {
        let releases = sqlx::query_scalar("SELECT count(*) FROM release")
            .fetch_one(pool)
            .await
            .unwrap();
        let bottles = sqlx::query_scalar("SELECT count(*) FROM bottle")
            .fetch_one(pool)
            .await
            .unwrap();
        (releases, bottles)
    }

    #[tokio::test]
    async fn creates_once_and_replay_does_not_add_rows() {
        let (_dir, pool, address, sessions, headers) = fixture().await;
        assert_eq!(
            save(&address, &sessions, &pool, &headers, BODY).await,
            StatusCode::CREATED
        );
        assert_eq!(counts(&pool).await, (1, 1));
        assert_eq!(
            save(&address, &sessions, &pool, &headers, BODY).await,
            StatusCode::CONFLICT
        );
        assert_eq!(counts(&pool).await, (1, 1));
        let row: (i64, i64, String) =
            sqlx::query_as("SELECT capacity_ml, remaining_ml, status FROM bottle")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(row, (700, 700, "sealed".into()));
    }

    fn manual_body_with(fields: &str) -> String {
        let body = std::str::from_utf8(BODY)
            .unwrap()
            .strip_suffix('}')
            .unwrap();
        format!("{body}{fields}}}")
    }

    #[tokio::test]
    async fn manual_strength_persists_values_and_distinguishes_zero_from_unknown() {
        for (fields, expected) in [
            ("", (None, None)),
            (r#", "age_years":null, "abv_bp":null"#, (None, None)),
            (r#", "age_years":0, "abv_bp":0"#, (Some(0), Some(0))),
            (r#", "age_years":65535"#, (Some(65535), None)),
            (r#", "abv_bp":10000"#, (None, Some(10000))),
            (r#", "age_years":12, "abv_bp":4625"#, (Some(12), Some(4625))),
        ] {
            let (_dir, pool, address, sessions, headers) = fixture().await;
            let submit = async |body: &str| {
                save(&address, &sessions, &pool, &headers, body.as_bytes()).await
            };
            assert_eq!(
                submit(&manual_body_with(fields)).await,
                StatusCode::CREATED,
                "{fields}"
            );
            let replay = manual_body_with(r#", "age_years":7, "abv_bp":4000"#);
            assert_eq!(submit(&replay).await, StatusCode::CONFLICT);
            assert_eq!(counts(&pool).await, (1, 1));
            let row: (Option<i64>, Option<i64>) = sqlx::query_as(
                "SELECT r.age_years, r.abv_bp FROM release r JOIN bottle b ON b.release_id = r.id",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(row, expected, "{fields}");
        }
    }

    #[tokio::test]
    async fn manual_strength_rejects_invalid_shapes_and_values_without_writes() {
        let (_dir, pool, address, sessions, headers) = fixture().await;
        let submit =
            async |body: &str| save(&address, &sessions, &pool, &headers, body.as_bytes()).await;
        for field in ["age_years", "abv_bp"] {
            for value in [r#""12""#, "true", "[]", "{}", "01"] {
                let body = manual_body_with(&format!(r#", "{field}":{value}"#));
                assert_eq!(submit(&body).await, StatusCode::BAD_REQUEST, "{body}");
            }
            for (first, second) in [("null", "0"), ("0", "null")] {
                let body = manual_body_with(&format!(r#", "{field}":{first}, "{field}":{second}"#));
                assert_eq!(submit(&body).await, StatusCode::BAD_REQUEST, "{body}");
            }
            for value in ["-1", "1.5", "1.0", "1e0", "4294967296"] {
                let body = manual_body_with(&format!(r#", "{field}":{value}"#));
                assert_eq!(
                    submit(&body).await,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "{body}"
                );
            }
        }
        for fields in [
            r#", "age_years":65536, "abv_bp":0"#,
            r#", "age_years":0, "abv_bp":10001"#,
        ] {
            let body = manual_body_with(fields);
            assert_eq!(
                submit(&body).await,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{body}"
            );
        }
        let unconfirmed = manual_body_with(r#", "age_years":12, "abv_bp":4625"#)
            .replace("\"confirm\":true", "\"confirm\":false");
        assert_eq!(submit(&unconfirmed).await, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(submit(MAPPED).await, StatusCode::BAD_REQUEST);
        assert_eq!(counts(&pool).await, (0, 0));
    }

    async fn seed_choices(pool: &SqlitePool) {
        sqlx::query(
            "INSERT INTO release (id, name, revision) VALUES
             (x'00112233445566778899aabbccddeeff', 'Reviewed', 9007199254740993),
             (x'11112233445566778899aabbccddeeff', 'Other', 9007199254740993)",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO barcode (gtin14, release_id, package_ml) VALUES
             ('00000000000116', x'00112233445566778899aabbccddeeff', 750),
             ('00000000000116', x'00112233445566778899aabbccddeeff', 4294967295),
             ('00000000000116', x'11112233445566778899aabbccddeeff', 700)",
        )
        .execute(pool)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn mapped_save_requires_exact_current_choice_and_creates_only_the_bottle() {
        let (_dir, pool, address, sessions, headers) = fixture().await;
        let submit = async |body: &str| {
            save_mapped(&address, &sessions, &pool, &headers, body.as_bytes()).await
        };
        assert_eq!(submit(MAPPED).await, StatusCode::CONFLICT); // missing release
        seed_choices(&pool).await;
        for mismatched in [
            MAPPED.replace(REVIEWED_RELEASE, OTHER_RELEASE),
            MAPPED.replace("750", "700"),
            MAPPED.replace("EAN_8", "UPC_E"), // same digits, different GTIN
            MAPPED.replace("9007199254740993", "9007199254740992"),
        ] {
            assert_eq!(
                submit(&mismatched).await,
                StatusCode::CONFLICT,
                "{mismatched}"
            );
        }
        assert_eq!(counts(&pool).await, (2, 0));
        let selected = MAPPED.replace("750", "4294967295");
        assert_eq!(submit(&selected).await, StatusCode::CREATED);
        assert_eq!(submit(&selected).await, StatusCode::CONFLICT);
        let row: (String, String, i64, i64, String, String, i64) = sqlx::query_as(
            "SELECT lower(hex(b.id)), lower(hex(b.release_id)), b.capacity_ml, b.remaining_ml,
                    b.status, b.location, r.revision
             FROM bottle b JOIN release r ON b.release_id = r.id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            row,
            (
                BOTTLE_DRAFT.into(),
                REVIEWED_RELEASE.into(),
                i64::from(u32::MAX),
                i64::from(u32::MAX),
                "sealed".into(),
                "Shelf".into(),
                9_007_199_254_740_993,
            )
        );
        sqlx::query("UPDATE release SET archive_at=CURRENT_TIMESTAMP, revision=revision+1 WHERE name='Reviewed'")
            .execute(&pool)
            .await
            .unwrap();
        let retired = MAPPED
            .replace(BOTTLE_DRAFT, "00000000000040008000000000000003")
            .replace("9007199254740993", "9007199254740994");
        assert_eq!(submit(&retired).await, StatusCode::CONFLICT);
        assert_eq!(counts(&pool).await, (2, 1));
        let mappings: i64 = sqlx::query_scalar("SELECT count(*) FROM barcode")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(mappings, 3);
    }

    #[tokio::test]
    async fn mapped_save_distinguishes_shape_values_and_denial() {
        let (_dir, pool, address, sessions, headers) = fixture().await;
        let submit = async |body: &str| {
            save_mapped(&address, &sessions, &pool, &headers, body.as_bytes()).await
        };
        for body in [
            r#"["00000000000040008000000000000002",true,"00112233445566778899aabbccddeeff","9007199254740993","EAN_8","00000116",750,"Shelf"]"#.into(),
            MAPPED.replace(",\"location\":\"Shelf\"", ""),
            MAPPED.replace("true", "true,\"confirm\":true"),
            MAPPED.replace("true", "true,\"name\":\"Synthetic\""),
            MAPPED.replace("true", "true,\"age_years\":12"),
            MAPPED.replace("true", "true,\"abv_bp\":null"),
            MAPPED.replace("\"9007199254740993\"", "9007199254740993"),
            MAPPED.replace("750", "\"750\""),
        ] {
            assert_eq!(submit(&body).await, StatusCode::BAD_REQUEST, "{body}");
        }
        for body in [
            MAPPED.replace("true", "false"),
            MAPPED.replace(BOTTLE_DRAFT, "00000000000010008000000000000002"),
            MAPPED.replace(BOTTLE_DRAFT, "00000000000040004000000000000002"),
            MAPPED.replace(BOTTLE_DRAFT, "0000000000004000800000000000000A"),
            MAPPED.replace(REVIEWED_RELEASE, &REVIEWED_RELEASE.to_ascii_uppercase()),
            MAPPED.replace("9007199254740993", "0"),
            MAPPED.replace("9007199254740993", "01"),
            MAPPED.replace("9007199254740993", "+1"),
            MAPPED.replace("9007199254740993", "9223372036854775808"),
            MAPPED.replace("EAN_8", "ean8"),
            MAPPED.replace("00000116", "00000117"),
            MAPPED.replace("750", "0"),
            MAPPED.replace("750", "-1"),
            MAPPED.replace("750", "750.5"),
            MAPPED.replace("750", "4294967296"),
            MAPPED.replace("Shelf", " "),
            MAPPED.replace("Shelf", "a\\nb"),
            MAPPED.replace("Shelf", "a\\u0000b"),
            MAPPED.replace("Shelf", &"é".repeat(257)),
        ] {
            assert_eq!(
                submit(&body).await,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{body}"
            );
        }
        let accepted = MAPPED
            .replace("9007199254740993", "9223372036854775807")
            .replace("Shelf", "");
        let at_limit = format!("{accepted:<MAX_BODY$}");
        assert_eq!(submit(&at_limit).await, StatusCode::CONFLICT);
        let oversized = format!("{at_limit} ");
        assert_eq!(submit(&oversized).await, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(counts(&pool).await, (0, 0));
        seed_choices(&pool).await;
        for name in [
            header::HOST,
            header::ORIGIN,
            header::COOKIE,
            header::HeaderName::from_static("x-caskhead-csrf"),
        ] {
            let mut bad = headers.clone();
            bad.remove(name);
            assert_eq!(
                save_mapped(&address, &sessions, &pool, &bad, MAPPED.as_bytes()).await,
                StatusCode::FORBIDDEN
            );
        }
        assert_eq!(counts(&pool).await, (2, 0));
    }

    #[tokio::test]
    async fn cancelling_during_commit_keeps_revocation_behind_the_write() {
        cancel_during_commit(false).await;
    }

    #[tokio::test]
    async fn cancelling_mapped_save_keeps_revocation_behind_the_write() {
        cancel_during_commit(true).await;
    }

    async fn cancel_during_commit(mapped: bool) {
        use std::time::Duration;
        use tokio::time::timeout;

        let (_dir, reader, address, sessions, headers) = fixture().await;
        let release_count = if mapped {
            seed_choices(&reader).await;
            2
        } else {
            0
        };
        let save_draft = async |pool: &SqlitePool| {
            if mapped {
                save_mapped(&address, &sessions, pool, &headers, MAPPED.as_bytes()).await
            } else {
                save(&address, &sessions, pool, &headers, BODY).await
            }
        };
        // A dedicated writer makes the hook deterministic. Read committed state
        // from a separate connection, not one waiting on the blocked worker.
        let writer = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with((*reader.connect_options()).clone())
            .await
            .unwrap();
        let (arrived, committing) = tokio::sync::oneshot::channel();
        let (resume, paused) = std::sync::mpsc::channel();
        let mut arrived = Some(arrived);
        let mut connection = writer.acquire().await.unwrap();
        connection
            .lock_handle()
            .await
            .unwrap()
            .set_commit_hook(move || {
                let Some(notify) = arrived.take() else {
                    return true;
                };
                let _ = notify.send(());
                paused.recv_timeout(Duration::from_secs(10)).is_ok()
            });
        drop(connection);

        // Drop the request future just as SQLite is committing.
        tokio::select! {
            status = save_draft(&writer) => panic!("early response: {status}"),
            reached = timeout(Duration::from_secs(5), committing) => reached.unwrap().unwrap(),
        }
        assert_eq!(counts(&reader).await, (release_count, 0));
        let revoke = async { sessions.lock().await.revoke() };
        tokio::pin!(revoke);
        tokio::select! {
            biased;
            () = &mut revoke => panic!("revoked before SQLite finished committing"),
            () = std::future::ready(()) => (),
        }
        resume.send(()).unwrap();
        timeout(Duration::from_secs(5), revoke).await.unwrap();
        let after = if mapped { release_count } else { 1 };
        assert_eq!(counts(&reader).await, (after, 1));
        assert_eq!(save_draft(&writer).await, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn reopening_preserves_the_purchase_but_not_phone_access() {
        let (dir, pool, address, sessions, headers) = fixture().await;
        assert_eq!(
            save(&address, &sessions, &pool, &headers, BODY).await,
            StatusCode::CREATED
        );
        drop(sessions);
        pool.close().await;

        let pool = crate::storage::open(dir.path()).await.unwrap();
        let restarted = Arc::new(Mutex::new(PhoneSessions::default()));
        let mut fresh: serde_json::Value = serde_json::from_slice(BODY).unwrap();
        fresh["draft"] = "0000000000004000800000000000000300000000000040008000000000000004".into();
        let fresh = serde_json::to_vec(&fresh).unwrap();
        assert_eq!(
            save(&address, &restarted, &pool, &headers, &fresh).await,
            StatusCode::FORBIDDEN
        );
        assert_eq!(counts(&pool).await, (1, 1));
        pool.close().await;
    }

    #[tokio::test]
    async fn idle_expiry_requires_pairing_and_an_explicit_save() {
        use axum::{body::Body, extract::ConnectInfo, http::Request};
        use hyper::service::Service;
        use hyper_util::service::TowerToHyperService;
        use std::net::SocketAddr;

        let (_dir, pool, address, sessions, old) = fixture().await;
        let router = crate::web::phone_router_with_entry(address.clone(), sessions.clone(), &pool);
        let service = TowerToHyperService::new(router);
        let request = |headers: &HeaderMap, body: Body| {
            let peer: SocketAddr = "192.168.1.3:12345".parse().unwrap();
            let mut post = Request::post("/bottles")
                .extension(ConnectInfo(peer))
                .body(body)
                .unwrap();
            *post.headers_mut() = headers.clone();
            post.headers_mut()
                .insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
            post
        };
        sessions.lock().await.observe_idle_expiry();
        let denied = service.call(request(&old, Body::from(BODY))).await.unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        assert_eq!(counts(&pool).await, (0, 0));

        let fresh = {
            let mut gate = sessions.lock().await;
            pair(&address, &mut gate)
        };
        let denied = service.call(request(&old, Body::from(BODY))).await.unwrap();
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        let unconfirmed = std::str::from_utf8(BODY)
            .unwrap()
            .replace(r#""confirm":true"#, r#""confirm":false"#);
        let rejected = service
            .call(request(&fresh, Body::from(unconfirmed)))
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(counts(&pool).await, (0, 0));

        let saved = service
            .call(request(&fresh, Body::from(BODY)))
            .await
            .unwrap();
        assert_eq!(saved.status(), StatusCode::CREATED);
        assert_eq!(counts(&pool).await, (1, 1));
    }

    #[tokio::test]
    async fn denied_and_revoked_writes_create_nothing() {
        let (_dir, pool, address, sessions, headers) = fixture().await;
        let body = manual_body_with(r#", "age_years":12, "abv_bp":4625"#);
        for name in [
            header::HOST,
            header::ORIGIN,
            header::COOKIE,
            header::HeaderName::from_static("x-caskhead-csrf"),
        ] {
            let mut bad = headers.clone();
            bad.remove(name);
            assert_eq!(
                save(&address, &sessions, &pool, &bad, body.as_bytes()).await,
                StatusCode::FORBIDDEN
            );
        }
        sessions.lock().await.revoke();
        assert_eq!(
            save(&address, &sessions, &pool, &headers, body.as_bytes()).await,
            StatusCode::FORBIDDEN
        );
        assert_eq!(counts(&pool).await, (0, 0));
    }

    #[tokio::test]
    async fn rejects_bad_shapes_and_values_without_writes() {
        let (_dir, pool, address, sessions, headers) = fixture().await;
        let body = std::str::from_utf8(BODY).unwrap();
        let bad = [
            body.replace("\"confirm\":true", "\"confirm\":false"),
            body.replace("\"confirm\":true", "\"confirm\":true,\"confirm\":true"),
            body.replace("\"confirm\":true", "\"confirm\":true,\"other\":1"),
            body.replace("\"name\":\"Synthetic rye\"", "\"name\":\"\""),
            body.replace("\"capacity_ml\":700", "\"capacity_ml\":0"),
            body.replace(
                "00000000000040008000000000000001",
                "0000000000004000800000000000000A",
            ),
            body.replace(
                "00000000000040008000000000000001",
                "00000000000010008000000000000001",
            ),
            body.replace("\"Shelf\"", "\"a\\nb\""),
            "[]".into(),
        ];
        for body in bad {
            assert!(
                !save(&address, &sessions, &pool, &headers, body.as_bytes())
                    .await
                    .is_success()
            );
        }
        assert_eq!(
            save(
                &address,
                &sessions,
                &pool,
                &headers,
                &vec![b' '; 12 * 1024 + 1]
            )
            .await,
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(counts(&pool).await, (0, 0));
    }
}
