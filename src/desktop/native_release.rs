//! F01/N03: recover a shared-release edit after its native reply is lost.
use super::*;
use serde_json::{Value, json};

#[tokio::test]
async fn native_shared_release_lost_reply_reopens_with_fresh_authority() {
    legacy_ui!(native native_shared_release_lost_reply_reopens_with_fresh_authority);
    const RELEASE: &str = "00000000000000000000000000000000";
    const PEER: &str = "11111111111111111111111111111111";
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
    let snapshot = |cookie: &str, csrf: &str, release: &str, revision: &str| {
        Request::get("/owner/release")
            .header(header::HOST, HOST)
            .header(header::COOKIE, cookie)
            .header("x-caskhead-csrf", csrf)
            .header("x-caskhead-release", release)
            .header("x-caskhead-revision", revision)
            .body(Body::empty())
            .unwrap()
    };
    let post = |cookie: &str, edit: &Value| {
        Request::post("/owner/release")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(edit.to_string()))
            .unwrap()
    };
    let response = service
        .call(snapshot(&old_cookie, &old_csrf, RELEASE, "1"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let mut edit: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(edit["purchases"], "2");
    assert_eq!(edit["name"], "Synthetic rye");
    edit["csrf"] = old_csrf.clone().into();
    edit["confirm"] = true.into();
    edit["release"] = RELEASE.into();
    edit["revision"] = "1".into();
    edit["brand"] = "Changed brand".into();
    edit["notes"] = "Changed notes".into();
    let saved = service.call(post(&old_cookie, &edit)).await.unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // The database committed, but the native client did not receive the reply.
    drop(saved);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    for request in [
        snapshot(&old_cookie, &old_csrf, RELEASE, "2"),
        post(&old_cookie, &edit),
    ] {
        assert_eq!(
            service.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        service.call(post(&cookie, &edit)).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    let page = service.call(read(COLLECTION, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert_eq!(html.matches(&format!("Release ID: {RELEASE}")).count(), 2);
    assert_eq!(html.matches(&format!("Release ID: {PEER}")).count(), 1);
    assert_eq!(
        html.matches(&format!("data-shared=\"{RELEASE}\" data-revision=\"2\""))
            .count(),
        2
    );
    assert_eq!(
        html.matches(&format!("data-shared=\"{PEER}\" data-revision=\"1\""))
            .count(),
        1
    );
    let csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    assert_eq!(
        service
            .call(snapshot(&cookie, &old_csrf, RELEASE, "2"))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    for (id, revision, purchases, brand, notes) in [
        (RELEASE, "2", "2", "Changed brand", "Changed notes"),
        (PEER, "1", "1", "Peer brand", "Peer notes"),
    ] {
        let response = service
            .call(snapshot(&cookie, csrf, id, revision))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let actual: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            actual,
            json!({"purchases": purchases, "name": "Synthetic rye", "brand": brand,
            "kind": "", "age_years": "", "abv_bp": "", "batch": "", "release_year": "",
            "mash_bill": "", "cask": "", "notes": notes})
        );
    }
    // Even with fresh authority the old reviewed revision cannot replay the edit.
    edit["csrf"] = csrf.into();
    assert_eq!(
        service.call(post(&cookie, &edit)).await.unwrap().status(),
        StatusCode::CONFLICT
    );
    let releases: Vec<(String, String, String, String, i64)> = sqlx::query_as(
        "SELECT lower(hex(id)), name, brand, notes, revision FROM release ORDER BY id",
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
                "Changed brand".into(),
                "Changed notes".into(),
                2
            ),
            (
                PEER.into(),
                "Synthetic rye".into(),
                "Peer brand".into(),
                "Peer notes".into(),
                1
            ),
        ]
    );
    let bottles: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT lower(hex(id)), lower(hex(release_id)), location, revision FROM bottle ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        bottles,
        vec![
            (RELEASE.into(), RELEASE.into(), "First shelf".into(), 1),
            (
                "22222222222222222222222222222222".into(),
                RELEASE.into(),
                "Second shelf".into(),
                1
            ),
            (
                "33333333333333333333333333333333".into(),
                PEER.into(),
                "Peer shelf".into(),
                1
            ),
        ]
    );
}
