use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use hyper::service::Service;
use hyper_util::service::TowerToHyperService;

const HOST: &str = "127.0.0.1:8080";
const ORIGIN: &str = "http://127.0.0.1:8080";
const COLLECTION: &str = "/owner/collection";
const CATALOG: &str = "/owner/print/0";
const NATIVE_ROOT: &str = if cfg!(target_os = "macos") {
    r#"<html lang="en" data-native-desktop data-native-recovery="Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead." data-native-files-unavailable>"#
} else {
    r#"<html lang="en" data-native-desktop data-native-recovery="Desktop disconnected. Unsaved edits won’t carry over. Close this window and reopen Caskhead.">"#
};

#[test]
fn only_the_macos_viewer_lacks_file_controls() {
    for macos in [false, true] {
        assert_eq!(viewer_attributes(false, macos), "");
    }
    let linux = viewer_attributes(true, false);
    assert!(!linux.contains("data-native-files-unavailable"));
    assert_eq!(
        viewer_attributes(true, true),
        format!("{linux} data-native-files-unavailable")
    );
    assert_eq!(
        format!(r#"<html lang="en"{}>"#, draft_links_mode(true)),
        NATIVE_ROOT
    );
    assert_eq!(draft_links_mode(false), "");
}

fn read(path: &str, cookie: Option<&str>) -> Request<Body> {
    let mut req = Request::get(path).header(header::HOST, HOST);
    if let Some(cookie) = cookie {
        req = req.header(header::COOKIE, cookie);
    }
    req.body(Body::empty()).unwrap()
}

fn submit(path: &str, origin: &str, cookie: Option<&str>, body: String) -> Request<Body> {
    let mut req = Request::post(path)
        .header(header::HOST, HOST)
        .header(header::ORIGIN, origin)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(cookie) = cookie {
        req = req.header(header::COOKIE, cookie);
    }
    req.body(Body::from(body)).unwrap()
}

#[tokio::test]
async fn desktop_collection_errors_return_to_settings_without_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    let launch = DesktopAccess::new().unwrap();
    let service = TowerToHyperService::new(launch.router(8080, &pool).unwrap());
    let cookie = format!("{COOKIE}={}", launch.credential());
    pool.close().await;
    let invalid = service
        .call(read("/owner/collection/0", Some(&cookie)))
        .await
        .unwrap();
    let unavailable = service.call(read(COLLECTION, Some(&cookie))).await.unwrap();
    for (response, status) in [
        (invalid, StatusCode::BAD_REQUEST),
        (unavailable, StatusCode::INTERNAL_SERVER_ERROR),
        (collection::timed_out(true), StatusCode::REQUEST_TIMEOUT),
    ] {
        assert_eq!(response.status(), status);
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        assert!(html.contains(r#"<a href="/owner/collection">Try the first page</a>"#));
        assert!(html.contains(r#"<a href="/owner">Desktop settings</a>"#));
        assert!(!html.contains("owner session"));
    }
}

#[tokio::test]
async fn desktop_session_is_provisioned_only_by_the_launcher() {
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    let launch = DesktopAccess::new().unwrap();
    let service = TowerToHyperService::new(launch.router(8080, &pool).unwrap());
    let cookie = format!("{COOKIE}={}", launch.credential());
    assert!(std::fs::read_dir(dir.path()).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("owner-")
    }));
    for path in [
        COLLECTION,
        CATALOG,
        "/owner",
        "/owner/form.js",
        "/owner/draft-links.js",
    ] {
        let reply = service.call(read(path, None)).await.unwrap();
        assert_eq!(reply.status(), StatusCode::UNAUTHORIZED);
        assert!(!reply.headers().contains_key(header::SET_COOKIE));
    }
    for cookie in [None, Some(cookie.as_str())] {
        // Even the fallback passes through the private listener guard.
        let denied = if cookie.is_some() {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::UNAUTHORIZED
        };
        for request in [
            read("/owner/login", cookie),
            submit("/owner/login", ORIGIN, cookie, "token=unused".into()),
            read("/owner/pair.js", cookie),
        ] {
            let reply = service.call(request).await.unwrap();
            assert_eq!(reply.status(), denied);
            assert!(!reply.headers().contains_key(header::SET_COOKIE));
        }
    }
    let mut rebound = read(COLLECTION, Some(&cookie));
    rebound
        .headers_mut()
        .insert(header::HOST, HeaderValue::from_static("localhost:8080"));
    assert_eq!(
        service.call(rebound).await.unwrap().status(),
        StatusCode::BAD_REQUEST
    );

    let account = service.call(read("/owner", Some(&cookie))).await.unwrap();
    assert_eq!(account.status(), StatusCode::OK);
    let body = to_bytes(account.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains("Desktop settings"));
    assert!(html.contains(NATIVE_ROOT));
    let csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let valid = format!("csrf={csrf}");
    for (origin, body) in [
        ("http://127.0.0.1:8081", valid.clone()),
        (ORIGIN, "csrf=wrong".into()),
    ] {
        assert_eq!(
            service
                .call(submit("/owner/logout", origin, Some(&cookie), body))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    for _ in 0..2 {
        let reply = service.call(read(COLLECTION, Some(&cookie))).await.unwrap();
        assert_eq!(reply.status(), StatusCode::OK);
        assert_eq!(reply.headers()[header::CACHE_CONTROL], "no-store");
        assert!(
            reply
                .headers()
                .contains_key(header::CONTENT_SECURITY_POLICY)
        );
        assert!(!reply.headers().contains_key(header::SET_COOKIE));
        let body = to_bytes(reply.into_body(), 64 * 1024).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        assert!(html.contains(r#"<a href="/owner">Desktop settings</a>"#));
        assert!(!html.contains(r#"<a href="/owner">Owner session</a>"#));
        assert!(html.contains(NATIVE_ROOT));
        for import_link in [
            r#"href="/owner/import">Import CSV</a>"#,
            r#"href="/owner/import">import a CSV</a>"#,
        ] {
            assert_eq!(html.contains(import_link), !cfg!(target_os = "macos"));
        }
        assert!(html.contains(r#"href="/owner/new">Add a sealed bottle</a>"#));
        for id in ["wish-editor", "wishlist-view", "convert-editor"] {
            let template = html
                .split_once(&format!(r#"<template id="{id}""#))
                .unwrap()
                .1
                .split_once("</template>")
                .unwrap()
                .0;
            assert!(template.contains(r#"<a href="/owner">Desktop settings</a>"#));
        }
    }
    for path in [
        "/owner/new",
        "/owner/dashboard",
        "/owner/import",
        "/owner/flights",
        "/owner/infinity",
        "/owner/sets",
    ] {
        let reply = service.call(read(path, Some(&cookie))).await.unwrap();
        assert_eq!(reply.status(), StatusCode::OK, "{path}");
        let body = to_bytes(reply.into_body(), 64 * 1024).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        if matches!(
            path,
            "/owner/new" | "/owner/import" | "/owner/flights" | "/owner/infinity" | "/owner/sets"
        ) {
            assert!(html.contains(NATIVE_ROOT), "{path}");
            assert!(
                html.contains(r#"<script defer src="/owner/draft-links.js"></script>"#),
                "{path}"
            );
            assert!(
                html.contains(r#"<template id="draft-links-template">"#),
                "{path}"
            );
        }
        assert!(
            html.contains(r#"<a href="/owner">Desktop settings</a>"#),
            "{path}"
        );
        assert!(
            !html.contains(r#"<a href="/owner">Owner session</a>"#),
            "{path}"
        );
    }
    let catalog = service.call(read(CATALOG, Some(&cookie))).await.unwrap();
    assert_eq!(catalog.status(), StatusCode::OK);
    assert_eq!(catalog.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(catalog.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(!html.contains("browser’s Print command"));
    assert_eq!(html.contains("Ctrl+P"), cfg!(target_os = "linux"));
    assert!(!html.contains(csrf));

    let active = service
        .call(read(DISCONNECTED_PATH, Some(&cookie)))
        .await
        .unwrap();
    assert_eq!(active.status(), StatusCode::NOT_FOUND);
    let logout = service
        .call(submit("/owner/logout", ORIGIN, Some(&cookie), valid))
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::SEE_OTHER);
    assert_eq!(logout.headers()[header::LOCATION], DISCONNECTED_PATH);
    assert!(
        logout.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    for (path, cookie, expected) in [
        (DISCONNECTED_PATH, None, StatusCode::UNAUTHORIZED),
        (COLLECTION, Some(cookie.as_str()), StatusCode::UNAUTHORIZED),
        (CATALOG, Some(cookie.as_str()), StatusCode::UNAUTHORIZED),
        ("/owner", Some(cookie.as_str()), StatusCode::UNAUTHORIZED),
    ] {
        let reply = service.call(read(path, cookie)).await.unwrap();
        assert_eq!(reply.status(), expected);
        assert_eq!(reply.headers()[header::CACHE_CONTROL], "no-store");
        assert!(!reply.headers().contains_key(header::SET_COOKIE));
        let body = to_bytes(reply.into_body(), 4096).await.unwrap();
        assert_eq!(body.as_ref(), DISCONNECTED_PAGE.as_bytes());
    }
    let mut bad_host = read(DISCONNECTED_PATH, None);
    bad_host
        .headers_mut()
        .insert(header::HOST, HeaderValue::from_static("localhost:8080"));
    for request in [bad_host, read("/owner/disconnected?ignored=1", None)] {
        let reply = service.call(request).await.unwrap();
        assert_eq!(reply.status(), StatusCode::BAD_REQUEST);
    }

    let fresh = DesktopAccess::new().unwrap();
    let new_cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    assert_eq!(
        service
            .call(read(COLLECTION, Some(&cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        service
            .call(read(COLLECTION, Some(&new_cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    drop(fresh);
    assert_eq!(
        service
            .call(read(COLLECTION, Some(&new_cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn saved_flights_remain_private_to_each_desktop_session_after_restart() {
    const INDEX: &str = "/owner/saved-flights";
    const OLDER: &str = "/owner/saved-flights/00112233445546778899aabbccddeeff";
    const HOST_PAGE: &str = "/owner/flights/00112233445546778899aabbccddeeff";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status) VALUES
             (zeroblob(16), zeroblob(16), 700, 50, 'opened'),
             (x'00000000000000000000000000000001', zeroblob(16), 700, 50, 'opened');
         INSERT INTO flight (id, slot_count) VALUES (x'00112233445546778899aabbccddeeff', 2);
         INSERT INTO flight_item (flight_id, slot, bottle_id)
             SELECT flight.id, 1, zeroblob(16) FROM flight
             UNION ALL SELECT flight.id, 2, x'00000000000000000000000000000001' FROM flight;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    for path in [INDEX, OLDER, HOST_PAGE] {
        assert_eq!(
            service.call(read(path, None)).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let setup = service
        .call(read("/owner/flights", Some(&old_cookie)))
        .await
        .unwrap();
    let html = to_bytes(setup.into_body(), 64 * 1024).await.unwrap();
    assert!(
        std::str::from_utf8(&html)
            .unwrap()
            .contains("href=\"/owner/saved-flights\"")
    );
    let page = service.call(read(INDEX, Some(&old_cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains(r#"<a href="/owner">Desktop settings</a>"#));
    assert!(!html.contains(r#"<a href="/owner">Owner session</a>"#));
    assert!(html.contains(&format!(r#"href="{HOST_PAGE}""#)));
    assert!(!html.contains("Synthetic rye"));
    drop(first);
    assert_eq!(
        service
            .call(read(INDEX, Some(&old_cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let second = DesktopAccess::new().unwrap();
    let new_cookie = format!("{COOKIE}={}", second.credential());
    let service = TowerToHyperService::new(second.router(8080, &pool).unwrap());
    for path in [INDEX, OLDER, HOST_PAGE] {
        assert_eq!(
            service
                .call(read(path, Some(&old_cookie)))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let page = service.call(read(INDEX, Some(&new_cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let after = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    assert_eq!(after, body);
    let host = service
        .call(read(HOST_PAGE, Some(&new_cookie)))
        .await
        .unwrap();
    assert_eq!(host.status(), StatusCode::OK);
    let body = to_bytes(host.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains("Synthetic rye"));
    assert!(html.contains(NATIVE_ROOT));
    assert!(html.contains("/owner/flight-actions.js"));
}

#[test]
fn live_desktop_does_not_inherit_standalone_deadlines() {
    let launch = DesktopAccess::new().unwrap();
    let now = Instant::now();
    let mut desktop = launch.access(now).unwrap();
    let request = read(
        COLLECTION,
        Some(&format!("{COOKIE}={}", launch.credential())),
    );
    let tomorrow = now + Duration::from_secs(24 * 60 * 60);
    assert!(authenticate(&mut desktop, request.headers(), tomorrow).is_ok());
    drop(launch);
    assert!(authenticate(&mut desktop, request.headers(), tomorrow).is_err());
}
