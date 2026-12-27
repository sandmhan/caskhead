//! F04/N03: recover a contents correction after its native reply is lost.
use super::*;

#[tokio::test]
async fn native_contents_lost_reply_survives_restart_without_replay() {
    legacy_ui!(native native_contents_lost_reply_survives_restart_without_replay);
    const BOTTLE: &str = "00000000000000000000000000000000";
    const SIBLING: &str = "11111111111111111111111111111111";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status, location) VALUES
         (zeroblob(16), zeroblob(16), 750, 750, 'sealed', 'First shelf'),
         (x'11111111111111111111111111111111', zeroblob(16), 500, 500, 'sealed', 'Second shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let page = service
        .call(read(COLLECTION, Some(&old_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    let old_csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    assert!(html.contains(&format!("data-contents=\"{BOTTLE}\" data-revision=\"1\" data-status=\"sealed\" data-capacity=\"750\" data-remaining=\"750\"")));
    let post = |cookie: &str, csrf: &str| {
        let edit = serde_json::json!({
            "csrf": csrf, "confirm": true, "bottle": BOTTLE, "revision": "1",
            "capacity_ml": 700, "remaining_ml": 325, "status": "opened"
        });
        Request::post("/owner/contents")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(edit.to_string()))
            .unwrap()
    };
    let saved = service.call(post(&old_cookie, &old_csrf)).await.unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // The handler committed, but the native client lost the response.
    drop(saved);
    drop(service);
    drop(first);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    for request in [
        read(COLLECTION, Some(&old_cookie)),
        post(&old_cookie, &old_csrf),
    ] {
        assert_eq!(
            service.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        service
            .call(post(&cookie, &old_csrf))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let page = service.call(read(COLLECTION, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    let csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    for (id, details, location, revision, status, capacity, remaining) in [
        (
            BOTTLE,
            "Opened · 325 of 700 mL remaining",
            "First shelf",
            "2",
            "opened",
            "700",
            "325",
        ),
        (
            SIBLING,
            "Sealed · 500 of 500 mL remaining",
            "Second shelf",
            "1",
            "sealed",
            "500",
            "500",
        ),
    ] {
        let marker = format!("Bottle ID: {id}");
        assert_eq!(html.matches(&marker).count(), 1);
        let card = html
            .split(r#"<li class="bottle-card">"#)
            .filter_map(|part| part.split_once("</li>"))
            .map(|(card, _)| card)
            .find(|card| card.contains(&marker))
            .unwrap();
        assert!(card.contains("Release ID: 00000000000000000000000000000000"));
        assert!(card.contains(details));
        assert!(card.contains(&format!("Location: {location}")));
        assert!(card.contains(&format!("data-contents=\"{id}\" data-revision=\"{revision}\" data-status=\"{status}\" data-capacity=\"{capacity}\" data-remaining=\"{remaining}\"")));
    }
    assert_eq!(
        service.call(post(&cookie, csrf)).await.unwrap().status(),
        StatusCode::CONFLICT
    );
    let rows: Vec<(String, i64, i64, String, i64)> = sqlx::query_as(
        "SELECT lower(hex(id)), capacity_ml, remaining_ml, status, revision FROM bottle ORDER BY id",
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(
        rows,
        vec![
            (BOTTLE.into(), 700, 325, "opened".into(), 2),
            (SIBLING.into(), 500, 500, "sealed".into(), 1)
        ]
    );
}
