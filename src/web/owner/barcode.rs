//! Explicit owner confirmation of a barcode mapping; never edits a purchase or release.
use super::{Reply, Shared, entry};
use crate::{
    domain::{
        Barcode, ReleaseId, Symbology,
        catalog_matches::{CatalogChoice, CatalogMapping},
    },
    storage::barcodes::{self, Error},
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
use std::num::NonZeroU32;

pub(super) const PATH: &str = "/owner/barcode";
const INVALID: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;

pub(super) async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("barcode.js"),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirmation {
    csrf: String,
    confirm: bool,
    release: String,
    revision: String,
    format: String,
    digits: String,
    // Reject non-numbers as malformed and out-of-range numbers as invalid.
    package_ml: serde_json::Number,
}

fn confirmation(
    state: &Shared,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<(CatalogMapping, i64), StatusCode> {
    let request = entry::owner_json(state, headers, body, |r: &Confirmation| &r.csrf)?;
    if !request.confirm {
        return Err(INVALID);
    }
    let release_id = ReleaseId(entry::identifier(&request.release)?);
    let revision = entry::version(&request.revision)?;
    let symbology = match request.format.as_str() {
        "UPC_A" => Symbology::UpcA,
        "UPC_E" => Symbology::UpcE,
        "EAN_8" => Symbology::Ean8,
        "EAN_13" => Symbology::Ean13,
        _ => return Err(INVALID),
    };
    let barcode = Barcode::new(symbology, &request.digits).map_err(|_| INVALID)?;
    let package_ml = request
        .package_ml
        .as_u64()
        .and_then(|ml| u32::try_from(ml).ok())
        .and_then(NonZeroU32::new)
        .ok_or(INVALID)?;
    let choice = CatalogChoice {
        release_id,
        package_ml,
    };
    Ok((CatalogMapping { barcode, choice }, revision))
}

pub(super) async fn save(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let (mapping, revision) = confirmation(&state, &headers, &body)?;
    barcodes::save_mapping_at_revision(&pool, &mapping, revision)
        .await
        .map_err(|error| match error {
            Error::ReleaseNotActive => StatusCode::CONFLICT,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        })?;
    Ok(Redirect::to("/owner/collection").into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web::owner::{Access, Session};
    use std::{
        sync::{Arc, Mutex},
        time::Instant,
    };

    const VALID: &str = r#"{"csrf":"review-token","confirm":true,"release":"00112233445566778899aabbccddeeff","revision":"9007199254740993","format":"EAN_8","digits":"00000116","package_ml":750}"#;

    fn admit(body: &str, cookie: &str) -> Result<(CatalogMapping, i64), StatusCode> {
        let now = Instant::now();
        let state = Arc::new(Mutex::new(Access::Active(Session {
            session: "signed-in".into(),
            csrf: "review-token".into(),
            start: now,
            last: now,
            filters: Default::default(),
            filter_version: 0,
            preview: None,
        })));
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        confirmation(&state, &headers, body.as_bytes())
    }

    #[tokio::test]
    async fn native_barcode_route_limits_body_and_requires_current_active_release() {
        use axum::{body::Body, http::Request};
        use hyper::service::Service;
        use hyper_util::service::TowerToHyperService;

        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        let router = crate::web::owner_router(8080, &pool).unwrap();
        let token_file = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|file| {
                file.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("owner-8080-")
            })
            .unwrap();
        let token = std::fs::read_to_string(token_file).unwrap();
        let send = |request| TowerToHyperService::new(router.clone()).call(request);
        let login = send(
            Request::post("/owner/login")
                .header(header::HOST, "127.0.0.1:8080")
                .header(header::ORIGIN, "http://127.0.0.1:8080")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(format!("token={}", token.trim_end())))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(login.status(), StatusCode::SEE_OTHER);
        let cookie = login.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        let get = |path| {
            Request::get(path)
                .header(header::HOST, "127.0.0.1:8080")
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap()
        };
        let page = send(get("/owner")).await.unwrap();
        let page = axum::body::to_bytes(page.into_body(), 16 * 1024)
            .await
            .unwrap();
        let html = std::str::from_utf8(&page).unwrap();
        let csrf = html
            .split_once("name=\"csrf\" value=\"")
            .unwrap()
            .1
            .split_once('"')
            .unwrap()
            .0;
        let body = VALID.replace("review-token", csrf);
        let post = |origin: &str, body: String| {
            Request::post("/owner/barcode")
                .header(header::HOST, "127.0.0.1:8080")
                .header(header::ORIGIN, origin)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, cookie)
                .body(Body::from(body))
                .unwrap()
        };
        let asset = send(get("/owner/barcode.js")).await.unwrap();
        assert_eq!(asset.status(), StatusCode::OK);
        assert_eq!(
            asset.headers()[header::CONTENT_TYPE],
            "text/javascript; charset=utf-8"
        );
        assert_eq!(asset.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            send(post("http://wrong.invalid", body.clone()))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );

        let origin = "http://127.0.0.1:8080";
        let at_limit = format!("{body:<1024}");
        let oversized = format!("{at_limit} ");
        assert_eq!(
            send(post(origin, oversized)).await.unwrap().status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(
            send(post(origin, body.clone())).await.unwrap().status(),
            StatusCode::CONFLICT
        );

        sqlx::query("INSERT INTO release (id, name, revision) VALUES (x'00112233445566778899aabbccddeeff', 'Synthetic', 9007199254740993)")
            .execute(&pool).await.unwrap();
        for body in [at_limit, body.clone()] {
            let response = send(post(origin, body)).await.unwrap();
            assert_eq!(response.status(), StatusCode::SEE_OTHER);
            assert_eq!(response.headers()[header::LOCATION], "/owner/collection");
        }
        let stale = body.replace("9007199254740993", "9007199254740992");
        assert_eq!(
            send(post(origin, stale)).await.unwrap().status(),
            StatusCode::CONFLICT
        );
        let inventory: (i64, i64) =
            sqlx::query_as("SELECT revision, (SELECT count(*) FROM bottle) FROM release")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(inventory, (9_007_199_254_740_993, 0));
        sqlx::query("UPDATE release SET archive_at=CURRENT_TIMESTAMP, revision=revision+1")
            .execute(&pool)
            .await
            .unwrap();
        let retired = body.replace("9007199254740993", "9007199254740994");
        assert_eq!(
            send(post(origin, retired)).await.unwrap().status(),
            StatusCode::CONFLICT
        );
        pool.close().await;
    }

    #[test]
    fn confirmed_mapping_preserves_format_digits_and_exact_revision() {
        for (format, digits, key) in [
            ("UPC_A", "012000003455", "00012000003455"),
            ("UPC_E", "00000116", "00000100000016"),
            ("EAN_8", "00000116", "00000000000116"),
            ("EAN_13", "0012000003455", "00012000003455"),
        ] {
            let body = VALID
                .replace("EAN_8", format)
                .replace("00000116\"", &format!("{digits}\""))
                .replace("750", "4294967295");
            let (mapping, revision) = admit(&body, "caskhead_owner=signed-in").unwrap();
            assert_eq!(mapping.barcode.original(), digits);
            assert_eq!(mapping.barcode.gtin14(), key);
            assert_eq!(
                mapping.choice.release_id,
                ReleaseId(0x0011_2233_4455_6677_8899_aabb_ccdd_eeff_u128.to_be_bytes())
            );
            assert_eq!(mapping.choice.package_ml.get(), u32::MAX);
            assert_eq!(revision, 9_007_199_254_740_993);
        }
    }

    #[test]
    fn confirmation_distinguishes_malformed_invalid_and_denied_requests() {
        let check = |body: &str, status| {
            assert_eq!(
                admit(body, "caskhead_owner=signed-in"),
                Err(status),
                "{body}"
            );
        };
        for body in [
            r#"["review-token",true,"00112233445566778899aabbccddeeff","9007199254740993","EAN_8","00000116",750]"#.into(),
            VALID.replace(",\"package_ml\":750", ""),
            VALID.replace("\"confirm\":true", "\"confirm\":true,\"confirm\":true"),
            VALID.replace("\"confirm\":true", "\"confirm\":true,\"other\":0"),
            VALID.replace("\"9007199254740993\"", "9007199254740993"),
            VALID.replace("750", "\"750\""),
        ] {
            check(&body, StatusCode::BAD_REQUEST);
        }
        for body in [
            VALID.replace("true", "false"),
            VALID.replace("00112233445566778899aabbccddeeff", "not-hex"),
            VALID.replace("9007199254740993", "01"),
            VALID.replace("9007199254740993", "9223372036854775808"),
            VALID.replace("EAN_8", "ean8"),
            VALID.replace("00000116\"", "00000117\""),
            VALID.replace("750", "0"),
            VALID.replace("750", "-1"),
            VALID.replace("750", "750.5"),
            VALID.replace("750", "4294967296"),
        ] {
            check(&body, StatusCode::UNPROCESSABLE_ENTITY);
        }
        check(
            &VALID.replace("review-token", "wrong"),
            StatusCode::FORBIDDEN,
        );
        assert_eq!(
            admit(VALID, "caskhead_phone=signed-in"),
            Err(StatusCode::UNAUTHORIZED),
        );
    }
}
