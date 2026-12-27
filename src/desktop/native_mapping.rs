//! F06/N03: a peer's shared-release edit invalidates a native barcode review.
use super::*;
use serde_json::{Value, json};

#[tokio::test]
async fn native_barcode_review_rejects_peer_release_change() {
    legacy_ui!(native native_barcode_review_rejects_peer_release_change);
    const RELEASE: &str = "00000000000000000000000000000000";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name, brand, notes) VALUES
         (zeroblob(16), 'Synthetic rye', 'Original brand', 'Original notes');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
         VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let first = DesktopAccess::new().unwrap();
    let peer = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let peer_cookie = format!("{COOKIE}={}", peer.credential());
    let original = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let peer_service = TowerToHyperService::new(peer.router(8080, &pool).unwrap());

    let page = original
        .call(read(COLLECTION, Some(&old_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains(&format!(r#"data-barcode="{RELEASE}" data-revision="1""#)));
    let old_csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    // The client reviews this mapping against the revision in the original page.
    let mapping = |cookie: &str, csrf: &str| {
        Request::post("/owner/barcode")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({
                    "csrf": csrf, "confirm": true, "release": RELEASE, "revision": "1",
                    "format": "EAN_8", "digits": "00000116", "package_ml": 750
                })
                .to_string(),
            ))
            .unwrap()
    };

    let page = peer_service
        .call(read(COLLECTION, Some(&peer_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    let peer_csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let snapshot = |cookie: &str, csrf: &str, revision: &str| {
        Request::get("/owner/release")
            .header(header::HOST, HOST)
            .header(header::COOKIE, cookie)
            .header("x-caskhead-csrf", csrf)
            .header("x-caskhead-release", RELEASE)
            .header("x-caskhead-revision", revision)
            .body(Body::empty())
            .unwrap()
    };
    let response = peer_service
        .call(snapshot(&peer_cookie, peer_csrf, "1"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let mut edit: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(edit["brand"], "Original brand");
    edit["csrf"] = peer_csrf.into();
    edit["confirm"] = true.into();
    edit["release"] = RELEASE.into();
    edit["revision"] = "1".into();
    edit["brand"] = "Peer brand".into();
    edit["notes"] = "Peer notes".into();
    let response = peer_service
        .call(
            Request::post("/owner/release")
                .header(header::HOST, HOST)
                .header(header::ORIGIN, ORIGIN)
                .header(header::COOKIE, &peer_cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(edit.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        original
            .call(mapping(&old_cookie, &old_csrf))
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM barcode")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);

    drop(original);
    drop(first);
    let fresh = DesktopAccess::new().unwrap();
    let fresh_cookie = format!("{COOKIE}={}", fresh.credential());
    let fresh_service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    for request in [
        read(COLLECTION, Some(&old_cookie)),
        mapping(&old_cookie, &old_csrf),
    ] {
        assert_eq!(
            fresh_service.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let page = fresh_service
        .call(read(COLLECTION, Some(&fresh_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains(&format!(r#"data-barcode="{RELEASE}" data-revision="2""#)));
    let csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let response = fresh_service
        .call(snapshot(&fresh_cookie, csrf, "2"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let saved: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(saved["name"], "Synthetic rye");
    assert_eq!(saved["brand"], "Peer brand");
    assert_eq!(saved["notes"], "Peer notes");
    assert_eq!(
        fresh_service
            .call(mapping(&fresh_cookie, csrf))
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM barcode")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}
