//! Native-only barcode readback after an unconfirmed mapping save.
use super::*;
use serde_json::{Value, json};

const RELEASE: &str = "00000000000000000000000000000000";
const OTHER: &str = "00000000000000000000000000000001";
const CHECK: &str = "/owner/barcode/check";

fn post(path: &str, origin: &str, cookie: Option<&str>, body: String) -> Request<Body> {
    let mut request = Request::post(path)
        .header(header::HOST, HOST)
        .header(header::ORIGIN, origin)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    request.body(Body::from(body)).unwrap()
}

fn lookup(csrf: &str) -> Value {
    json!({"csrf": csrf, "release": RELEASE, "format": "EAN_8", "digits": "00000116", "package_ml": 750})
}

async fn csrf(service: &TowerToHyperService<axum::Router>, cookie: &str) -> String {
    let response = service.call(read("/owner", Some(cookie))).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    std::str::from_utf8(&body)
        .unwrap()
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn native_mapping_check_is_private_read_only_and_survives_restart() {
    legacy_ui!(native native_mapping_check_is_private_read_only_and_survives_restart);
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Synthetic rye'),
         (x'00000000000000000000000000000001', 'Other synthetic release');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
         VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let old_csrf = csrf(&service, &old_cookie).await;
    let saved = service
        .call(post(
            "/owner/barcode",
            ORIGIN,
            Some(&old_cookie),
            json!({
                "csrf": old_csrf, "confirm": true, "release": RELEASE, "revision": "1",
                "format": "EAN_8", "digits": "00000116", "package_ml": 750
            })
            .to_string(),
        ))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // Commit succeeded, but the response never reached the native client.
    drop(saved);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    let fresh_csrf = csrf(&service, &cookie).await;
    assert_ne!(old_csrf, fresh_csrf);
    let valid = lookup(&fresh_csrf);
    let baseline: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT gtin14, lower(hex(release_id)), package_ml FROM barcode ORDER BY gtin14, release_id, package_ml"
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(
        baseline,
        vec![("00000000000116".into(), RELEASE.into(), 750)]
    );

    for (body, expected) in [
        (valid.clone(), true),
        (
            {
                let mut v = valid.clone();
                v["package_ml"] = 700.into();
                v
            },
            false,
        ),
        (
            {
                let mut v = valid.clone();
                v["release"] = OTHER.into();
                v
            },
            false,
        ),
    ] {
        let response = service
            .call(post(CHECK, ORIGIN, Some(&cookie), body.to_string()))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let bytes = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap(),
            json!({"matched": expected})
        );
    }
    for (origin, credential, body, status) in [
        (ORIGIN, None, valid.to_string(), StatusCode::UNAUTHORIZED),
        (
            ORIGIN,
            Some(old_cookie.as_str()),
            lookup(&old_csrf).to_string(),
            StatusCode::UNAUTHORIZED,
        ),
        (
            ORIGIN,
            Some(cookie.as_str()),
            lookup(&old_csrf).to_string(),
            StatusCode::FORBIDDEN,
        ),
        (
            "http://127.0.0.1:8081",
            Some(cookie.as_str()),
            valid.to_string(),
            StatusCode::FORBIDDEN,
        ),
        (
            ORIGIN,
            Some(cookie.as_str()),
            {
                let mut v = valid.clone();
                v["digits"] = "00000117".into();
                v.to_string()
            },
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            ORIGIN,
            Some(cookie.as_str()),
            {
                let mut v = valid.clone();
                v["confirm"] = true.into();
                v.to_string()
            },
            StatusCode::BAD_REQUEST,
        ),
        (
            ORIGIN,
            Some(cookie.as_str()),
            format!("{:<1025}", valid.to_string()),
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
    ] {
        let response = service
            .call(post(CHECK, origin, credential, body))
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
    let at_limit = format!("{:<1024}", valid.to_string());
    assert_eq!(at_limit.len(), 1024);
    let response = service
        .call(post(CHECK, ORIGIN, Some(&cookie), at_limit))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap(),
        json!({"matched": true})
    );

    // A signed-in browser service must not expose this native-only route.
    let browser = TowerToHyperService::new(crate::web::owner_router(8080, &pool).unwrap());
    let token_file = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("owner-8080-")
        })
        .unwrap();
    let token = std::fs::read_to_string(token_file).unwrap();
    let login = browser
        .call(submit(
            "/owner/login",
            ORIGIN,
            None,
            format!("token={}", token.trim_end()),
        ))
        .await
        .unwrap();
    assert_eq!(login.status(), StatusCode::SEE_OTHER);
    let browser_cookie = login.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let browser_csrf = csrf(&browser, &browser_cookie).await;
    assert_eq!(
        browser
            .call(post(
                CHECK,
                ORIGIN,
                Some(&browser_cookie),
                lookup(&browser_csrf).to_string()
            ))
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    let after: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT gtin14, lower(hex(release_id)), package_ml FROM barcode ORDER BY gtin14, release_id, package_ml"
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(after, baseline);
    let inventory: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM release), (SELECT sum(revision) FROM release), (SELECT count(*) FROM bottle), (SELECT sum(revision) FROM bottle)"
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(inventory, (2, 2, 1, 1));
}
