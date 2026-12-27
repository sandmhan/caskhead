//! F08/N03: a stale native tasting review cannot overwrite a peer's change.
use super::*;

#[tokio::test]
async fn native_tasting_rejects_peer_changed_bottle_after_review() {
    legacy_ui!(native native_tasting_rejects_peer_changed_bottle_after_review);
    const BOTTLE: &str = "00000000000000000000000000000000";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location)
         VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed', 'Synthetic shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let first = DesktopAccess::new().unwrap();
    let peer = DesktopAccess::new().unwrap();
    let first_cookie = format!("{COOKIE}={}", first.credential());
    let peer_cookie = format!("{COOKIE}={}", peer.credential());
    let first_service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let peer_service = TowerToHyperService::new(peer.router(8080, &pool).unwrap());
    let csrf = |html: &str| {
        html.split_once("name=\"csrf\" value=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .to_owned()
    };
    let page = first_service
        .call(read(COLLECTION, Some(&first_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&page).unwrap();
    let first_csrf = csrf(html);
    // This is the bottle revision and draft shown when the tasting was reviewed.
    let draft = html
        .split_once(&format!(
            r#"data-tasting="{BOTTLE}" data-revision="1" data-draft=""#
        ))
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    assert!(!draft.is_empty());
    let page = peer_service
        .call(read(COLLECTION, Some(&peer_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let peer_csrf = csrf(std::str::from_utf8(&page).unwrap());
    let post = |path: &str, cookie: &str, body: serde_json::Value| {
        Request::post(path)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let changed = peer_service
        .call(post(
            "/owner/contents",
            &peer_cookie,
            serde_json::json!({
                "csrf": peer_csrf, "confirm": true, "bottle": BOTTLE, "revision": "1",
                "capacity_ml": 700, "remaining_ml": 425, "status": "opened"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(changed.status(), StatusCode::SEE_OTHER);
    let rejected = first_service.call(post("/owner/tastings", &first_cookie, serde_json::json!({
        "csrf": first_csrf, "confirm": true, "draft": draft, "bottle": BOTTLE,
        "revision": "1", "date": "2024-02-29", "rating": "0", "nose": "Synthetic oak",
        "palate": "Synthetic fruit", "finish": "Long", "notes": "Synthetic note", "tags": ["Oak"]
    }))).await.unwrap();
    assert_eq!(rejected.status(), StatusCode::CONFLICT);
    drop(first_service);
    drop(peer_service);
    drop(first);
    drop(peer);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    assert_eq!(
        service
            .call(read(COLLECTION, Some(&first_cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let page = service.call(read(COLLECTION, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.headers()[header::CACHE_CONTROL], "no-store");
    let page = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&page).unwrap();
    assert!(html.contains(&format!("Bottle ID: {BOTTLE}")));
    assert!(html.contains("Opened · 425 of 700 mL remaining"));
    assert!(html.contains(&format!(r#"data-tasting="{BOTTLE}" data-revision="2""#)));
    let fresh_csrf = csrf(html);
    let history = Request::get("/owner/tastings")
        .header(header::HOST, HOST)
        .header(header::COOKIE, &cookie)
        .header("x-caskhead-csrf", &fresh_csrf)
        .header("x-caskhead-bottle", BOTTLE)
        .header("x-caskhead-revision", "2")
        .body(Body::empty())
        .unwrap();
    let history = service.call(history).await.unwrap();
    assert_eq!(history.status(), StatusCode::OK);
    let body = to_bytes(history.into_body(), 64 * 1024).await.unwrap();
    let history: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(history, serde_json::json!({"notes": [], "more": false}));
    let count: (i64,) = sqlx::query_as("SELECT count(*) FROM tasting")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count.0, 0);
    let bottle: (i64, i64, String, String, i64) = sqlx::query_as(
        "SELECT capacity_ml, remaining_ml, status, location, revision FROM bottle WHERE id = zeroblob(16)",
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(
        bottle,
        (700, 425, "opened".into(), "Synthetic shelf".into(), 2)
    );
}
