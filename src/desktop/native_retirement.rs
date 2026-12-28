//! F01/N03: inspect retirement and restoration after native replies are lost.
use super::*;
use serde_json::{Value, json};

#[tokio::test]
async fn native_retirement_and_restore_lost_replies_survive_restart() {
    legacy_ui!(native native_retirement_and_restore_lost_replies_survive_restart);
    const RELEASE: &str = "00000000000000000000000000000000";
    const PEER: &str = "11111111111111111111111111111111";
    const PATH: &str = "/owner/retirement";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name, brand, notes) VALUES
         (zeroblob(16), 'Synthetic rye', 'Original brand', 'Original notes'),
         (x'11111111111111111111111111111111', 'Synthetic rye', 'Peer brand', 'Peer notes');
         INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status, location) VALUES
         (zeroblob(16), zeroblob(16), 700, 700, 'sealed', 'First shelf'),
         (x'22222222222222222222222222222222', zeroblob(16), 500, 500, 'sealed', 'Second shelf'),
         (x'33333333333333333333333333333333', x'11111111111111111111111111111111', 700, 700, 'sealed', 'Peer shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let impact = |cookie: &str, csrf: &str, release: &str, revision: &str| {
        Request::get(PATH)
            .header(header::HOST, HOST)
            .header(header::COOKIE, cookie)
            .header("x-caskhead-csrf", csrf)
            .header("x-caskhead-release", release)
            .header("x-caskhead-revision", revision)
            .body(Body::empty())
            .unwrap()
    };
    let post = |cookie: &str, body: &Value| {
        Request::post(PATH)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };

    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let page = service
        .call(read(COLLECTION, Some(&old_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let old_csrf = std::str::from_utf8(&body)
        .unwrap()
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    let response = service
        .call(impact(&old_cookie, &old_csrf, RELEASE, "1"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"retired": false, "purchases": "2"})
    );
    let retire = json!({"csrf": old_csrf, "confirm": true, "release": RELEASE,
        "revision": "1", "purchases": "2", "action": "retire"});
    let saved = service.call(post(&old_cookie, &retire)).await.unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // The commit succeeded, but the native client never receives this reply.
    drop(saved);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let second = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", second.credential());
    let service = TowerToHyperService::new(second.router(8080, &pool).unwrap());
    for request in [
        impact(&old_cookie, &old_csrf, RELEASE, "2"),
        post(&old_cookie, &retire),
    ] {
        assert_eq!(
            service.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        service
            .call(impact(&cookie, &old_csrf, RELEASE, "2"))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        service.call(post(&cookie, &retire)).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    let page = service.call(read(COLLECTION, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert_eq!(html.matches(&format!("Release ID: {RELEASE}")).count(), 2);
    assert_eq!(
        html.matches(&format!(
            "data-retirement=\"{RELEASE}\" data-revision=\"2\" data-action=\"restore\""
        ))
        .count(),
        2
    );
    assert_eq!(
        html.matches(&format!(
            "data-retirement=\"{PEER}\" data-revision=\"1\" data-action=\"retire\""
        ))
        .count(),
        1
    );
    let csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    for (id, revision, retired, purchases) in [(RELEASE, "2", true, "2"), (PEER, "1", false, "1")] {
        let response = service
            .call(impact(&cookie, &csrf, id, revision))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"retired": retired, "purchases": purchases})
        );
    }
    let mut replay = retire.clone();
    replay["csrf"] = csrf.clone().into();
    assert_eq!(
        service.call(post(&cookie, &replay)).await.unwrap().status(),
        StatusCode::CONFLICT
    );
    let restore = json!({"csrf": csrf, "confirm": true, "release": RELEASE,
        "revision": "2", "purchases": "2", "action": "restore"});
    let saved = service.call(post(&cookie, &restore)).await.unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // Also lose the successful restore reply before restarting again.
    drop(saved);
    drop(second);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let third = DesktopAccess::new().unwrap();
    let fresh_cookie = format!("{COOKIE}={}", third.credential());
    let service = TowerToHyperService::new(third.router(8080, &pool).unwrap());
    for request in [
        impact(&cookie, &csrf, RELEASE, "3"),
        post(&cookie, &restore),
    ] {
        assert_eq!(
            service.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        service
            .call(impact(&fresh_cookie, &csrf, RELEASE, "3"))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        service
            .call(post(&fresh_cookie, &restore))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let page = service
        .call(read(COLLECTION, Some(&fresh_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert_eq!(html.matches(&format!("Release ID: {RELEASE}")).count(), 2);
    assert_eq!(
        html.matches(&format!(
            "data-retirement=\"{RELEASE}\" data-revision=\"3\" data-action=\"retire\""
        ))
        .count(),
        2
    );
    let fresh_csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    for (id, revision, purchases) in [(RELEASE, "3", "2"), (PEER, "1", "1")] {
        let response = service
            .call(impact(&fresh_cookie, fresh_csrf, id, revision))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"retired": false, "purchases": purchases})
        );
    }
    // The release is active again, so its state and purchase count alone would
    // allow the original retirement. Fresh authority must not make it replayable.
    for (action, mut replay) in [("retire", retire), ("restore", restore)] {
        replay["csrf"] = fresh_csrf.into();
        assert_eq!(
            service
                .call(post(&fresh_cookie, &replay))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT,
            "replayed {action}"
        );
    }
    let releases: Vec<(String, String, String, String, i64, Option<String>)> = sqlx::query_as(
        "SELECT lower(hex(id)), name, brand, notes, revision, archive_at FROM release ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        releases,
        vec![
            (
                RELEASE.into(),
                "Synthetic rye".into(),
                "Original brand".into(),
                "Original notes".into(),
                3,
                None
            ),
            (
                PEER.into(),
                "Synthetic rye".into(),
                "Peer brand".into(),
                "Peer notes".into(),
                1,
                None
            ),
        ]
    );
    let bottles: Vec<(String, String, i64, i64, String, String, i64)> = sqlx::query_as(
        "SELECT lower(hex(id)), lower(hex(release_id)), capacity_ml, remaining_ml, status, location, revision FROM bottle ORDER BY id",
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(
        bottles,
        vec![
            (
                RELEASE.into(),
                RELEASE.into(),
                700,
                700,
                "sealed".into(),
                "First shelf".into(),
                1
            ),
            (
                "22222222222222222222222222222222".into(),
                RELEASE.into(),
                500,
                500,
                "sealed".into(),
                "Second shelf".into(),
                1
            ),
            (
                "33333333333333333333333333333333".into(),
                PEER.into(),
                700,
                700,
                "sealed".into(),
                "Peer shelf".into(),
                1
            ),
        ]
    );
}
