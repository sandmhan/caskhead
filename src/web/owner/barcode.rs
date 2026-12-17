//! Explicit owner save and read-only verification of an exact barcode mapping.
use super::{Reply, Shared, entry, recheck};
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
pub(super) const CHECK: &str = "/owner/barcode/check";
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
    let revision = entry::version(&request.revision)?;
    let mapping = mapping(
        &request.release,
        &request.format,
        &request.digits,
        &request.package_ml,
    )?;
    Ok((mapping, revision))
}

fn mapping(
    release: &str,
    format: &str,
    digits: &str,
    package_ml: &serde_json::Number,
) -> Result<CatalogMapping, StatusCode> {
    let release_id = ReleaseId(entry::identifier(release)?);
    let symbology = match format {
        "UPC_A" => Symbology::UpcA,
        "UPC_E" => Symbology::UpcE,
        "EAN_8" => Symbology::Ean8,
        "EAN_13" => Symbology::Ean13,
        _ => return Err(INVALID),
    };
    let barcode = Barcode::new(symbology, digits).map_err(|_| INVALID)?;
    let package_ml = package_ml
        .as_u64()
        .and_then(|ml| u32::try_from(ml).ok())
        .and_then(NonZeroU32::new)
        .ok_or(INVALID)?;
    let choice = CatalogChoice {
        release_id,
        package_ml,
    };
    Ok(CatalogMapping { barcode, choice })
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lookup {
    csrf: String,
    release: String,
    format: String,
    digits: String,
    package_ml: serde_json::Number,
}

/// Report whether the reviewed tuple is stored now, not whether a specific save succeeded.
pub(super) async fn check(
    State(state): State<Shared>,
    Extension(pool): Extension<SqlitePool>,
    headers: HeaderMap,
    body: Bytes,
) -> Reply {
    let request = entry::owner_json(&state, &headers, &body, |r: &Lookup| &r.csrf)?;
    let mapping = mapping(
        &request.release,
        &request.format,
        &request.digits,
        &request.package_ml,
    )?;
    let result = barcodes::mapping_exists(&pool, &mapping).await;
    recheck(&state, &headers)?;
    let matched = result.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let json = serde_json::json!({ "matched": matched });
    Ok((
        [(header::CONTENT_TYPE, "application/json")],
        json.to_string(),
    )
        .into_response())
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

    const CHECK_BODY: &str = r#"{"csrf":"review-token","release":"00112233445566778899aabbccddeeff","format":"EAN_8","digits":"00000116","package_ml":750}"#;
    const COOKIE: &str = "caskhead_owner=signed-in";

    fn owner() -> Session {
        let now = Instant::now();
        Session {
            session: "signed-in".into(),
            csrf: "review-token".into(),
            start: now,
            last: now,
            filters: Default::default(),
            filter_version: 0,
            preview: None,
        }
    }

    fn admit(body: &str, cookie: &str) -> Result<(CatalogMapping, i64), StatusCode> {
        let state = Arc::new(Mutex::new(Access::Active(owner())));
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        confirmation(&state, &headers, body.as_bytes())
    }

    async fn seed_mapping(pool: &SqlitePool) {
        sqlx::query("INSERT INTO release (id, name) VALUES (x'00112233445566778899aabbccddeeff', 'Synthetic')")
            .execute(pool).await.unwrap();
        sqlx::query("INSERT INTO barcode (gtin14, release_id, package_ml) VALUES ('00000000000116', x'00112233445566778899aabbccddeeff', 750)")
            .execute(pool).await.unwrap();
    }

    #[tokio::test]
    async fn desktop_mapping_check_requires_owner_and_returns_only_exact_match() {
        use axum::{body::Body, http::Request};
        use hyper::service::Service;
        use hyper_util::service::TowerToHyperService;

        let dir = tempfile::tempdir().unwrap();
        let pool = crate::storage::open(dir.path()).await.unwrap();
        seed_mapping(&pool).await;
        let router = |access, desktop| {
            crate::web::owner::owner_routes(8080, &pool, None, Default::default(), access, desktop)
        };
        let desktop = TowerToHyperService::new(router(
            Access::Desktop {
                owner: owner(),
                revoked: Default::default(),
            },
            true,
        ));
        let origin = "http://127.0.0.1:8080";
        let post = |origin: &str, cookie: &str, body: String| {
            Request::post("/owner/barcode/check")
                .header(header::HOST, "127.0.0.1:8080")
                .header(header::ORIGIN, origin)
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::COOKIE, cookie)
                .body(Body::from(body))
                .unwrap()
        };
        let browser = TowerToHyperService::new(router(Access::Active(owner()), false));
        assert_eq!(
            browser
                .call(post(origin, COOKIE, CHECK_BODY.into()))
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
        let mut wrong_type = post(origin, COOKIE, CHECK_BODY.into());
        wrong_type
            .headers_mut()
            .insert(header::CONTENT_TYPE, "text/plain".parse().unwrap());
        let mut wrong_host = post(origin, COOKIE, CHECK_BODY.into());
        wrong_host
            .headers_mut()
            .insert(header::HOST, "127.0.0.1:8081".parse().unwrap());
        let mut with_query = post(origin, COOKIE, CHECK_BODY.into());
        *with_query.uri_mut() = "/owner/barcode/check?package_ml=750".parse().unwrap();
        let get = Request::get(CHECK)
            .header(header::HOST, "127.0.0.1:8080")
            .header(header::COOKIE, COOKIE)
            .body(Body::empty())
            .unwrap();
        for (request, status) in [
            (get, StatusCode::METHOD_NOT_ALLOWED),
            (with_query, StatusCode::BAD_REQUEST),
            (wrong_host, StatusCode::BAD_REQUEST),
            (
                post("http://wrong.invalid", COOKIE, CHECK_BODY.into()),
                StatusCode::FORBIDDEN,
            ),
            (
                post(origin, "caskhead_phone=signed-in", CHECK_BODY.into()),
                StatusCode::UNAUTHORIZED,
            ),
            (
                post(origin, COOKIE, CHECK_BODY.replace("review-token", "wrong")),
                StatusCode::FORBIDDEN,
            ),
            (wrong_type, StatusCode::UNSUPPORTED_MEDIA_TYPE),
            (
                post(origin, COOKIE, format!("{CHECK_BODY:<1025}")),
                StatusCode::PAYLOAD_TOO_LARGE,
            ),
        ] {
            assert_eq!(desktop.call(request).await.unwrap().status(), status);
        }
        let malformed = [
            CHECK_BODY.replace("\"format\"", "\"confirm\":true,\"format\""),
            CHECK_BODY.replace("\"format\"", "\"revision\":\"1\",\"format\""),
            CHECK_BODY.replace("750", "750,\"package_ml\":750"),
            CHECK_BODY.replace(",\"package_ml\":750", ""),
            CHECK_BODY.replace("750", "\"750\""),
        ];
        let invalid = [
            CHECK_BODY.replace("00112233445566778899aabbccddeeff", "not-hex"),
            CHECK_BODY.replace("EAN_8", "ean8"),
            CHECK_BODY.replace("00000116", "00000117"),
            CHECK_BODY.replace("750", "0"),
            CHECK_BODY.replace("750", "750.5"),
            CHECK_BODY.replace("750", "4294967296"),
        ];
        for (bodies, status) in [
            (malformed.as_slice(), StatusCode::BAD_REQUEST),
            (invalid.as_slice(), INVALID),
        ] {
            for body in bodies {
                let response = desktop
                    .call(post(origin, COOKIE, body.clone()))
                    .await
                    .unwrap();
                assert_eq!(response.status(), status, "{body}");
                assert!(
                    axum::body::to_bytes(response.into_body(), 128)
                        .await
                        .unwrap()
                        .is_empty()
                );
            }
        }
        for (body, matched) in [
            (format!("{CHECK_BODY:<1024}"), true),
            (CHECK_BODY.replace("EAN_8", "UPC_E"), false),
            (CHECK_BODY.replace("750", "700"), false),
        ] {
            let response = desktop.call(post(origin, COOKIE, body)).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            let body = axum::body::to_bytes(response.into_body(), 128)
                .await
                .unwrap();
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
                serde_json::json!({ "matched": matched })
            );
        }
        pool.close().await;
    }

    #[tokio::test]
    async fn desktop_mapping_check_does_not_report_a_result_after_revocation() {
        use std::{
            future::{Future, poll_fn},
            sync::atomic::{AtomicBool, Ordering},
            task::Poll,
        };

        let dir = tempfile::tempdir().unwrap();
        let writer = crate::storage::open(dir.path()).await.unwrap();
        seed_mapping(&writer).await;
        writer.close().await;
        let pool = crate::storage::open_current_read_only(dir.path())
            .await
            .unwrap();
        let connection = pool.acquire().await.unwrap();
        let revoked = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(Access::Desktop {
            owner: owner(),
            revoked: revoked.clone(),
        }));
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, COOKIE.parse().unwrap());
        let mut pending = std::pin::pin!(check(
            State(state),
            Extension(pool.clone()),
            headers,
            Bytes::from_static(CHECK_BODY.as_bytes()),
        ));
        // The only connection is held, so the first poll admits the request without returning data.
        poll_fn(|cx| {
            assert!(pending.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        revoked.store(true, Ordering::Release);
        drop(connection);
        assert!(matches!(pending.await, Err(StatusCode::UNAUTHORIZED)));
        pool.close().await;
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
