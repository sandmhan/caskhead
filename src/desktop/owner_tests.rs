use super::*;
use crate::ui_process::legacy_ui;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use hyper::service::Service;
use hyper_util::service::TowerToHyperService;

#[path = "native_acquisition.rs"]
mod native_acquisition;
#[path = "native_archive.rs"]
mod native_archive;
#[path = "native_bottle_filter.rs"]
mod native_bottle_filter;
#[path = "native_contents.rs"]
mod native_contents;
#[path = "native_csv.rs"]
mod native_csv;
#[path = "native_entry.rs"]
mod native_entry;
#[path = "native_filters.rs"]
mod native_filters;
#[path = "native_lookup.rs"]
mod native_lookup;
#[path = "native_mapping.rs"]
mod native_mapping;
#[path = "native_metadata.rs"]
mod native_metadata;
#[path = "native_release.rs"]
mod native_release;
#[path = "native_restore.rs"]
mod native_restore;
#[path = "native_retirement.rs"]
mod native_retirement;
#[path = "native_tasting.rs"]
mod native_tasting;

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
async fn desktop_collection_defaults_to_the_compiled_ui() {
    if crate::native_ui_subprocess(
        module_path!(),
        "desktop_collection_defaults_to_the_compiled_ui",
        None,
    )
    .await
    {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    let launch = DesktopAccess::new().unwrap();
    let service = TowerToHyperService::new(launch.router(8080, &pool).unwrap());
    let cookie = format!("{COOKIE}={}", launch.credential());
    let denied = service.call(read(COLLECTION, None)).await.unwrap();
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    let page = service.call(read(COLLECTION, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains(NATIVE_ROOT));
    assert_eq!(
        html.contains("/owner/ui/assets/owner.js"),
        cfg!(feature = "owner-ui")
    );
}

#[tokio::test]
async fn desktop_collection_errors_return_to_settings_without_sign_in() {
    legacy_ui!(native desktop_collection_errors_return_to_settings_without_sign_in);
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
async fn native_missing_collector_readback_keeps_navigation_without_retry() {
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    let launch = DesktopAccess::new().unwrap();
    let service = TowerToHyperService::new(launch.router(8080, &pool).unwrap());
    let cookie = format!("{COOKIE}={}", launch.credential());
    let id = "00112233445546778899aabbccddeeff";
    for (detail, list, label) in [
        ("/owner/infinity", "/owner/infinity", "Infinity ID"),
        ("/owner/sets", "/owner/sets", "Set ID"),
        ("/owner/flights", "/owner/saved-flights", "Flight ID"),
    ] {
        let path = format!("{detail}/{id}");
        let denied = service.call(read(&path, None)).await.unwrap();
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
        let response = service.call(read(&path, Some(&cookie))).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        assert!(html.contains(&format!("{label}: {id}")));
        assert!(html.contains(&format!(r#"href="{list}""#)));
        assert!(html.contains(r#"href="/owner/collection""#));
        assert!(html.contains("This does not prove the save failed"));
        assert!(html.contains("Do not resubmit"));
        assert!(!html.contains("data-csrf"));
        assert!(!html.contains("<form"));
    }
}

#[tokio::test]
async fn desktop_session_is_provisioned_only_by_the_launcher() {
    legacy_ui!(native desktop_session_is_provisioned_only_by_the_launcher);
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
async fn simultaneous_desktop_sessions_disconnect_independently() {
    legacy_ui!(native simultaneous_desktop_sessions_disconnect_independently);
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    let first = DesktopAccess::new().unwrap();
    let second = DesktopAccess::new().unwrap();
    assert!(first.credential() != second.credential());
    let first_cookie = format!("{COOKIE}={}", first.credential());
    let second_cookie = format!("{COOKIE}={}", second.credential());
    let first_service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let second_service = TowerToHyperService::new(second.router(8080, &pool).unwrap());

    for (service, peer_cookie) in [
        (&first_service, &second_cookie),
        (&second_service, &first_cookie),
    ] {
        assert_eq!(
            service
                .call(read(COLLECTION, Some(peer_cookie)))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let mut tokens = Vec::new();
    for (service, cookie) in [
        (&first_service, &first_cookie),
        (&second_service, &second_cookie),
    ] {
        let page = service.call(read("/owner", Some(cookie))).await.unwrap();
        assert_eq!(page.status(), StatusCode::OK);
        let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
        let csrf = std::str::from_utf8(&body)
            .unwrap()
            .split_once("name=\"csrf\" value=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        assert!(!csrf.is_empty());
        tokens.push(csrf.to_owned());
    }
    assert!(tokens[0] != tokens[1]);
    for (service, cookie, peer_csrf) in [
        (&first_service, &first_cookie, &tokens[1]),
        (&second_service, &second_cookie, &tokens[0]),
    ] {
        let response = service
            .call(submit(
                "/owner/logout",
                ORIGIN,
                Some(cookie),
                format!("csrf={peer_csrf}"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            service
                .call(read(COLLECTION, Some(cookie)))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
    }

    let logout = first_service
        .call(submit(
            "/owner/logout",
            ORIGIN,
            Some(&first_cookie),
            format!("csrf={}", tokens[0]),
        ))
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        first_service
            .call(read(COLLECTION, Some(&first_cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        second_service
            .call(read(COLLECTION, Some(&second_cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    let logout = second_service
        .call(submit(
            "/owner/logout",
            ORIGIN,
            Some(&second_cookie),
            format!("csrf={}", tokens[1]),
        ))
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        second_service
            .call(read(COLLECTION, Some(&second_cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn native_shared_release_save_rejects_peer_added_purchase() {
    legacy_ui!(native native_shared_release_save_rejects_peer_added_purchase);
    use serde_json::json;

    const RELEASE: &str = "00000000000000000000000000000000";
    const SECOND: &str = "00112233445546778899aabbccddeeff";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name, brand, notes) VALUES
             (zeroblob(16), 'Synthetic rye', 'Original brand', 'Original notes');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location)
         VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed', 'First shelf');",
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
    let mut tokens = Vec::new();
    for (service, cookie) in [
        (&first_service, &first_cookie),
        (&peer_service, &peer_cookie),
    ] {
        let response = service.call(read("/owner", Some(cookie))).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        tokens.push(
            html.split_once("name=\"csrf\" value=\"")
                .unwrap()
                .1
                .split('"')
                .next()
                .unwrap()
                .to_owned(),
        );
    }
    // Both reviews depend on the count, even though adding a purchase does
    // not change the release revision. Open both before the peer writes.
    let snapshot_request = |path: &str| {
        Request::get(path)
            .header(header::HOST, HOST)
            .header(header::COOKIE, &first_cookie)
            .header("x-caskhead-csrf", &tokens[0])
            .header("x-caskhead-release", RELEASE)
            .header("x-caskhead-revision", "1")
            .body(Body::empty())
            .unwrap()
    };
    let snapshot = async |path: &str| {
        let response = first_service.call(snapshot_request(path)).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };
    let impact = snapshot("/owner/retirement").await;
    assert_eq!(impact, json!({"purchases": "1", "retired": false}));
    let original = snapshot("/owner/release").await;
    assert_eq!(original["purchases"], "1");
    assert_eq!(original["name"], "Synthetic rye");
    assert_eq!(original["brand"], "Original brand");
    assert_eq!(original["notes"], "Original notes");
    let mut edit = original.clone();
    edit["csrf"] = tokens[0].clone().into();
    edit["confirm"] = true.into();
    edit["release"] = RELEASE.into();
    edit["revision"] = "1".into();
    edit["name"] = "Unwanted replacement".into();
    edit["notes"] = "Unwanted notes".into();
    let json_post = |path: &str, cookie: &str, body: serde_json::Value| {
        Request::post(path)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let added = peer_service
        .call(json_post(
            "/owner/new",
            &peer_cookie,
            json!({
                "csrf": tokens[1], "draft": SECOND, "confirm": true,
                "release": RELEASE, "revision": "1", "capacity_ml": 500,
                "location": "Peer shelf", "purchase_date": null,
                "cost_minor": null, "currency": null
            }),
        ))
        .await
        .unwrap();
    assert_eq!(added.status(), StatusCode::SEE_OTHER);
    let stale = first_service
        .call(json_post("/owner/release", &first_cookie, edit))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    let mut expected = original;
    expected["purchases"] = "2".into();
    assert_eq!(snapshot("/owner/release").await, expected);
    let stale = first_service
        .call(json_post(
            "/owner/retirement",
            &first_cookie,
            json!({
                "csrf": tokens[0], "confirm": true, "release": RELEASE,
                "revision": "1", "purchases": impact["purchases"], "action": "retire"
            }),
        ))
        .await
        .unwrap();
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    assert_eq!(
        snapshot("/owner/retirement").await,
        json!({"purchases": "2", "retired": false})
    );
    assert_eq!(snapshot("/owner/release").await, expected);
    let bottles: Vec<(String, String, i64, i64, String, String, i64)> = sqlx::query_as(
        "SELECT hex(id), hex(release_id), capacity_ml, remaining_ml, status, location, revision
         FROM bottle ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        bottles,
        vec![
            (
                RELEASE.to_uppercase(),
                RELEASE.to_uppercase(),
                700,
                700,
                "sealed".into(),
                "First shelf".into(),
                1
            ),
            (
                SECOND.to_uppercase(),
                RELEASE.to_uppercase(),
                500,
                500,
                "sealed".into(),
                "Peer shelf".into(),
                1
            ),
        ]
    );
}

#[tokio::test]
async fn native_exports_exclude_launcher_proof_and_csrf() {
    legacy_ui!(native native_exports_exclude_launcher_proof_and_csrf);
    use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};
    use std::io::{Cursor, Read};

    const CSV_LIMIT: usize = 64 * 1024;
    const ZIP_LIMIT: usize = 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Synthetic export rye');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location)
         VALUES (zeroblob(16), zeroblob(16), 700, 425, 'opened', 'Synthetic shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let launch = DesktopAccess::new().unwrap();
    let service = TowerToHyperService::new(launch.router(8080, &pool).unwrap());
    let proof = launch.credential();
    let cookie = format!("{COOKIE}={proof}");
    let page = service.call(read(COLLECTION, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), CSV_LIMIT).await.unwrap();
    let html = std::str::from_utf8(&page).expect("collection page should be UTF-8");
    let csrf = html
        .split_once(r#"name="csrf" value=""#)
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(value, _)| value)
        .expect("collection page should expose a CSRF value");
    let filter_version = html
        .split_once(r#"data-filter-version=""#)
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(value, _)| value)
        .expect("collection page should expose a filter version");
    assert!(!proof.is_empty() && !csrf.is_empty());
    let assert_no_credentials = |bytes: &[u8], payload: &str| {
        assert!(
            !bytes
                .windows(proof.len())
                .any(|window| window == proof.as_bytes()),
            "{payload} contains the launcher proof"
        );
        assert!(
            !bytes
                .windows(csrf.len())
                .any(|window| window == csrf.as_bytes()),
            "{payload} contains the session CSRF value"
        );
    };

    for (mode, attachment) in [("safe", "caskhead.csv"), ("raw", "caskhead-raw.csv")] {
        let mut request = read("/owner/export.csv", Some(&cookie));
        request
            .headers_mut()
            .insert("x-caskhead-csrf", HeaderValue::from_str(csrf).unwrap());
        request.headers_mut().insert(
            "x-caskhead-filters",
            HeaderValue::from_str(filter_version).unwrap(),
        );
        if mode == "raw" {
            request
                .headers_mut()
                .insert("x-caskhead-csv", HeaderValue::from_static("raw-confirmed"));
        }
        let csv = service.call(request).await.unwrap();
        assert_eq!(csv.status(), StatusCode::OK, "{mode} CSV");
        assert!(csv.headers()[header::CONTENT_TYPE] == "text/csv; charset=utf-8");
        let expected = format!("attachment; filename=\"{attachment}\"");
        assert!(csv.headers()[header::CONTENT_DISPOSITION] == expected.as_str());
        let csv = to_bytes(csv.into_body(), CSV_LIMIT).await.unwrap();
        assert_no_credentials(&csv, mode);
        let mut reader = csv::Reader::from_reader(csv.as_ref());
        let mut records = reader.records();
        let row = records
            .next()
            .and_then(Result::ok)
            .expect("CSV should contain a readable bottle row");
        assert!(
            row.get(3) == Some("Synthetic export rye")
                && row.get(12) == Some("425")
                && row.get(17) == Some("Synthetic shelf"),
            "{mode} CSV row should preserve the synthetic bottle"
        );
        assert!(
            records.next().is_none(),
            "{mode} CSV should contain one bottle row"
        );
    }

    let zip = service
        .call(submit(
            "/owner/backup.zip",
            ORIGIN,
            Some(&cookie),
            format!("csrf={csrf}&confirm=full"),
        ))
        .await
        .unwrap();
    assert_eq!(zip.status(), StatusCode::OK);
    assert!(zip.headers()[header::CONTENT_TYPE] == "application/zip");
    assert!(zip.headers()[header::CONTENT_DISPOSITION] == "attachment; filename=\"caskhead.zip\"");
    let zip = to_bytes(zip.into_body(), ZIP_LIMIT).await.unwrap();
    assert_no_credentials(&zip, "ZIP container");
    let mut archive = zip::ZipArchive::new(Cursor::new(zip))
        .unwrap_or_else(|_| panic!("backup should be a readable ZIP"));
    let scratch = tempfile::tempdir().unwrap();
    let database = scratch.path().join("caskhead.sqlite3");
    let mut remaining = ZIP_LIMIT;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .unwrap_or_else(|_| panic!("backup ZIP member should be readable"));
        // Read decoded bytes to EOF and limit the aggregate size independently of ZIP size.
        let mut contents = Vec::new();
        (&mut entry)
            .take(remaining as u64 + 1)
            .read_to_end(&mut contents)
            .unwrap_or_else(|_| panic!("backup ZIP member should decode cleanly"));
        assert!(
            contents.len() <= remaining,
            "synthetic ZIP exceeded the read budget"
        );
        remaining -= contents.len();
        assert_no_credentials(&contents, "decoded backup ZIP member");
        let name = entry
            .name()
            .unwrap_or_else(|_| panic!("backup ZIP member should have a readable name"));
        if name == "caskhead.sqlite3" {
            std::fs::write(&database, contents).unwrap();
        }
    }
    let options = SqliteConnectOptions::new()
        .filename(database)
        .read_only(true)
        .immutable(true);
    let mut copy = SqliteConnection::connect_with(&options)
        .await
        .unwrap_or_else(|_| panic!("backup should contain a readable database"));
    let row: (String, i64, String) = sqlx::query_as(
        "SELECT release.name, bottle.remaining_ml, bottle.location
         FROM bottle JOIN release ON bottle.release_id = release.id",
    )
    .fetch_one(&mut copy)
    .await
    .unwrap_or_else(|_| panic!("backup database should contain a readable bottle row"));
    assert!(
        row.0 == "Synthetic export rye" && row.1 == 425 && row.2 == "Synthetic shelf",
        "backup database should preserve the synthetic bottle"
    );
    copy.close().await.unwrap();
}

#[tokio::test]
async fn native_missing_flight_recovery_is_private_to_the_host_page() {
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    let launch = DesktopAccess::new().unwrap();
    let service = TowerToHyperService::new(launch.router(8080, &pool).unwrap());
    let cookie = format!("{COOKIE}={}", launch.credential());
    let id = "00112233445546778899aabbccddeeff";
    for suffix in ["/sheet", "/results", ""] {
        let path = format!("/owner/flights/{id}{suffix}");
        let denied = service.call(read(&path, None)).await.unwrap();
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
        let response = service.call(read(&path, Some(&cookie))).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        if !suffix.is_empty() {
            assert!(body.is_empty());
            continue;
        }
        let html = std::str::from_utf8(&body).unwrap();
        assert!(html.contains(&format!("Flight ID: {id}")));
        assert!(html.contains(r#"href="/owner/saved-flights""#));
        assert!(html.contains(r#"href="/owner/collection""#));
        assert!(html.contains("Do not resubmit"));
        assert!(!html.contains("data-csrf"));
        assert!(!html.contains("<form"));
    }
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

#[tokio::test]
async fn peer_stale_purchase_save_cannot_overwrite_metadata_or_acquisition() {
    legacy_ui!(native peer_stale_purchase_save_cannot_overwrite_metadata_or_acquisition);
    const BOTTLE: &str = "00000000000000000000000000000000";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status,
                             purchase_date, cost_minor, currency, location)
         VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed',
                 '2024-01-02', 3400, 'USD', 'Original shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let first = DesktopAccess::new().unwrap();
    let peer = DesktopAccess::new().unwrap();
    let first_cookie = format!("{COOKIE}={}", first.credential());
    let peer_cookie = format!("{COOKIE}={}", peer.credential());
    assert!(first_cookie != peer_cookie);
    let first_service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let peer_service = TowerToHyperService::new(peer.router(8080, &pool).unwrap());
    assert_eq!(
        peer_service
            .call(read("/owner", Some(&first_cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );

    let first_page = first_service
        .call(read("/owner", Some(&first_cookie)))
        .await
        .unwrap();
    assert_eq!(first_page.status(), StatusCode::OK);
    let first_page = to_bytes(first_page.into_body(), 64 * 1024).await.unwrap();
    let first_csrf = std::str::from_utf8(&first_page)
        .unwrap()
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let peer_page = peer_service
        .call(read("/owner", Some(&peer_cookie)))
        .await
        .unwrap();
    assert_eq!(peer_page.status(), StatusCode::OK);
    let peer_page = to_bytes(peer_page.into_body(), 64 * 1024).await.unwrap();
    let peer_csrf = std::str::from_utf8(&peer_page)
        .unwrap()
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    assert!(!first_csrf.is_empty() && !peer_csrf.is_empty() && first_csrf != peer_csrf);

    let selected = |path: &str, cookie: &str, csrf: &str, revision: &str| {
        Request::get(path)
            .header(header::HOST, HOST)
            .header(header::COOKIE, cookie)
            .header("x-caskhead-csrf", csrf)
            .header("x-caskhead-bottle", BOTTLE)
            .header("x-caskhead-revision", revision)
            .body(Body::empty())
            .unwrap()
    };
    let purchase = peer_service
        .call(selected("/owner/acquisition", &peer_cookie, peer_csrf, "1"))
        .await
        .unwrap();
    assert_eq!(purchase.status(), StatusCode::OK);
    let purchase = to_bytes(purchase.into_body(), 64 * 1024).await.unwrap();
    let original: serde_json::Value = serde_json::from_slice(&purchase).unwrap();
    assert_eq!(
        original,
        serde_json::json!({
            "purchase_date": "2024-01-02", "cost_minor": "3400",
            "currency": "USD", "location": "Original shelf"
        })
    );

    let metadata = serde_json::json!({
        "csrf": first_csrf, "confirm": true, "bottle": BOTTLE, "revision": "1",
        "tags": ["peer-check"], "fields": []
    });
    let saved = first_service
        .call(
            Request::post("/owner/metadata")
                .header(header::HOST, HOST)
                .header(header::ORIGIN, ORIGIN)
                .header(header::COOKIE, first_cookie.as_str())
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(metadata.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);

    let stale = serde_json::json!({
        "csrf": peer_csrf, "confirm": true, "bottle": BOTTLE, "revision": "1",
        "purchase_date": "2024-01-02", "cost_minor": "3400",
        "currency": "USD", "location": "Stale shelf"
    });
    let rejected = peer_service
        .call(
            Request::post("/owner/acquisition")
                .header(header::HOST, HOST)
                .header(header::ORIGIN, ORIGIN)
                .header(header::COOKIE, peer_cookie.as_str())
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(stale.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::CONFLICT);

    for (path, expected) in [
        (
            "/owner/metadata",
            serde_json::json!({"tags": ["peer-check"], "fields": []}),
        ),
        ("/owner/acquisition", original),
    ] {
        let response = peer_service
            .call(selected(path, &peer_cookie, peer_csrf, "2"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let actual: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(actual, expected, "{path}");
    }
}

#[tokio::test]
async fn native_wish_conversion_lost_reply_peer_conflict_and_restart_readback() {
    legacy_ui!(native native_wish_conversion_lost_reply_peer_conflict_and_restart_readback);
    const WISH: &str = "00000000000000000000000000000001";
    const WISHLIST: &str = "/owner/wishlist";
    const CONVERT: &str = "/owner/wishlist/convert";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO wishlist(id, draft_name, priority) VALUES
         (x'00000000000000000000000000000001', 'Synthetic wish', 'normal');",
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
    let mut sessions = Vec::new();
    for (service, cookie) in [
        (&first_service, &first_cookie),
        (&peer_service, &peer_cookie),
    ] {
        let page = service.call(read(COLLECTION, Some(cookie))).await.unwrap();
        assert_eq!(page.status(), StatusCode::OK);
        let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        let csrf = html
            .split_once("name=\"csrf\" value=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .to_owned();
        let draft = html
            .split_once(r#"<template id="convert-editor" data-draft=""#)
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .to_owned();
        assert_eq!(draft.len(), 64);
        sessions.push((csrf, draft));
    }
    let (first_csrf, first_draft) = &sessions[0];
    let (peer_csrf, peer_draft) = &sessions[1];
    assert_ne!(&first_draft[32..], &peer_draft[32..]);
    let wishlist = |cookie: &str, csrf: &str| {
        Request::get(WISHLIST)
            .header(header::HOST, HOST)
            .header(header::COOKIE, cookie)
            .header("x-caskhead-csrf", csrf)
            .body(Body::empty())
            .unwrap()
    };
    let convert = |cookie: &str, csrf: &str, draft: &str| {
        let body = serde_json::json!({
            "csrf": csrf, "confirm": true, "wish": WISH, "draft": draft,
            "release": null, "revision": null, "capacity_ml": 700,
            "location": "", "purchase_date": null, "cost_minor": null, "currency": null
        });
        Request::post(CONVERT)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    for (service, cookie, csrf) in [
        (&first_service, &first_cookie, first_csrf),
        (&peer_service, &peer_cookie, peer_csrf),
    ] {
        let response = service.call(wishlist(cookie, csrf)).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(page["more"], false);
        let wishes = page["wishes"].as_array().unwrap();
        assert_eq!(wishes.len(), 1);
        assert_eq!(wishes[0]["id"], WISH);
        assert_eq!(wishes[0]["name"], "Synthetic wish");
        assert!(wishes[0]["bottle"].is_null());
    }
    let saved = first_service
        .call(convert(&first_cookie, first_csrf, first_draft))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // The write completed, but its reply was not delivered to the native client.
    drop(saved);
    let rejected = peer_service
        .call(convert(&peer_cookie, peer_csrf, peer_draft))
        .await
        .unwrap();
    assert_eq!(rejected.status(), StatusCode::CONFLICT);
    drop(first);
    drop(peer);
    drop(first_service);
    drop(peer_service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let fresh_cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    for (cookie, csrf) in [(&first_cookie, first_csrf), (&peer_cookie, peer_csrf)] {
        assert_eq!(
            service.call(wishlist(cookie, csrf)).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let page = service
        .call(read(COLLECTION, Some(&fresh_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    let fresh_csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    assert_eq!(
        service
            .call(wishlist(&fresh_cookie, first_csrf))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let response = service
        .call(wishlist(&fresh_cookie, fresh_csrf))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let page: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(page["more"], false);
    let wishes = page["wishes"].as_array().unwrap();
    assert_eq!(wishes.len(), 1);
    assert_eq!(wishes[0]["id"], WISH);
    assert_eq!(wishes[0]["bottle"], &first_draft[32..]);
    let bottles: Vec<(String,)> = sqlx::query_as("SELECT lower(hex(id)) FROM bottle")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(bottles.len(), 1);
    assert_eq!(bottles[0].0, first_draft[32..]);
    let links: (i64,) = sqlx::query_as("SELECT count(*) FROM wishlist_conversion")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(links.0, 1);
}

#[tokio::test]
async fn native_infinity_add_lost_reply_survives_restart_without_replay() {
    legacy_ui!(native native_infinity_add_lost_reply_survives_restart_without_replay);
    const ID: &str = "00112233445546778899aabbccddeeff";
    const SOURCE: &str = "00000000000000000000000000000000";
    const PATH: &str = "/owner/infinity";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name, abv_bp) VALUES (zeroblob(16), 'Synthetic rye', 4800);
         INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status)
         VALUES (zeroblob(16), zeroblob(16), 700, 80, 'opened');
         INSERT INTO infinity(id, name, capacity_ml)
         VALUES (x'00112233445546778899aabbccddeeff', 'Synthetic blend', 100);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let page = service.call(read(PATH, Some(&old_cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let old_csrf = std::str::from_utf8(&body)
        .unwrap()
        .split_once("data-csrf=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    let add = |cookie: &str, csrf: &str| {
        let body = serde_json::json!({
            "csrf": csrf, "confirm": true, "infinity": ID, "action": "add",
            "revision": "1", "source": SOURCE, "bottle_revision": "1",
            "release_revision": "1", "volume_ml": 30
        });
        Request::post(PATH)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let saved = service.call(add(&old_cookie, &old_csrf)).await.unwrap();
    assert_eq!(saved.status(), StatusCode::NO_CONTENT);
    // The write committed, but the client never received its successful response.
    drop(saved);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    let detail = format!("{PATH}/{ID}");
    for request in [
        read(&detail, Some(&old_cookie)),
        add(&old_cookie, &old_csrf),
    ] {
        assert_eq!(
            service.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        service
            .call(add(&cookie, &old_csrf))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let page = service.call(read(&detail, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains("30 mL / 100 mL"));
    assert!(html.contains("<dt>Revision</dt><dd>2</dd>"));
    assert!(html.contains("<dt>Weighted ABV</dt><dd>48.00%</dd>"));
    let (_, ledger) = html.split_once("<h2>Ledger</h2>").unwrap();
    assert_eq!(
        ledger.matches("Added Synthetic rye · 48.00% ABV").count(),
        1
    );
    let fresh_csrf = html
        .split_once("data-csrf=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    // There is still enough liquid and space for another 30 mL. The stale
    // reviewed revisions, not the volume limits, must prevent a second debit.
    assert_eq!(
        service
            .call(add(&cookie, fresh_csrf))
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    type LedgerRow = (String, i64, i64, String, String, i64);
    let entries: Vec<LedgerRow> = sqlx::query_as(
        "SELECT lower(hex(infinity_id)), position, volume_ml, lower(hex(bottle_id)), source_name, abv_bp
         FROM infinity_entry ORDER BY infinity_id, position",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        entries,
        vec![(
            ID.into(),
            1,
            30,
            SOURCE.into(),
            "Synthetic rye".into(),
            4800
        )]
    );
    let blend: (i64,) = sqlx::query_as("SELECT revision FROM infinity")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(blend, (2,));
    let source: (i64, i64, String) =
        sqlx::query_as("SELECT remaining_ml, revision, status FROM bottle")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(source, (50, 2, "opened".into()));
    let history: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT revision, remaining_ml, status FROM bottle_history ORDER BY revision",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(history, vec![(1, 80, "opened".into())]);
}

#[tokio::test]
async fn native_csv_import_lost_reply_repreview_after_restart() {
    legacy_ui!(native native_csv_import_lost_reply_repreview_after_restart);
    use serde_json::json;

    const PREVIEW: &str = "/owner/import/preview";
    const COMMIT: &str = "/owner/import/commit";
    const CSV: &str = concat!(
        "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,",
        "batch,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes\r\n",
        "10112233-4455-4677-8899-aabbccddeeff,00112233-4455-4677-8899-aabbccddeeff,",
        "Synthetic brand,Synthetic rye,Rye,,,,12,47.50,Batch 1,750,500,opened,2024-01-02,",
        "12345,USD,Synthetic shelf,[],\"First line\nsecond, quoted line\"\r\n",
    );
    let request = |path: &str, cookie: &str, csrf: &str, confirmation: Option<(&str, &str)>| {
        let mut builder = Request::post(path)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "text/csv")
            .header("x-caskhead-csrf", csrf);
        if let Some((token, policy)) = confirmation {
            builder = builder
                .header("x-caskhead-preview", token)
                .header("x-caskhead-duplicates", policy)
                .header("x-caskhead-confirm", "import");
        }
        builder.body(Body::from(CSV)).unwrap()
    };

    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let page = service
        .call(read("/owner/import", Some(&old_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let old_csrf = std::str::from_utf8(&page)
        .unwrap()
        .split_once("id=\"csv-import\" data-csrf=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    let preview = service
        .call(request(PREVIEW, &old_cookie, &old_csrf, None))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let report: serde_json::Value =
        serde_json::from_slice(&to_bytes(preview.into_body(), 64 * 1024).await.unwrap()).unwrap();
    assert_eq!(report["data_records"], 1);
    assert_eq!(report["issues"], json!([]));
    let token = report["token"].as_str().unwrap().to_owned();
    assert_eq!(token.len(), 64);
    let counts: (i64, i64) =
        sqlx::query_as("SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM bottle)")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(counts, (0, 0));
    let saved = service
        .call(request(
            COMMIT,
            &old_cookie,
            &old_csrf,
            Some((token.as_str(), "reject")),
        ))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::OK);
    // Commit completed; the native client never received the successful reply.
    drop(saved);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let fresh_cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    for path in [PREVIEW, COMMIT] {
        let grant = if path == COMMIT {
            Some((token.as_str(), "skip"))
        } else {
            None
        };
        assert_eq!(
            service
                .call(request(path, &old_cookie, &old_csrf, grant))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            service
                .call(request(path, &fresh_cookie, &old_csrf, grant))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
    }
    let page = service
        .call(read("/owner/import", Some(&fresh_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let fresh_csrf = std::str::from_utf8(&page)
        .unwrap()
        .split_once("id=\"csv-import\" data-csrf=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    // Skip would return 200 if the stale grant were accepted. Reject would
    // also return 409 for the existing bottle, hiding a grant-check regression.
    assert_eq!(
        service
            .call(request(
                COMMIT,
                &fresh_cookie,
                fresh_csrf,
                Some((token.as_str(), "skip")),
            ))
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    let mut observer = pool.acquire().await.unwrap();
    let before: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    let preview = service
        .call(request(PREVIEW, &fresh_cookie, fresh_csrf, None))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let report: serde_json::Value =
        serde_json::from_slice(&to_bytes(preview.into_body(), 64 * 1024).await.unwrap()).unwrap();
    assert_eq!(report["data_records"], 1);
    assert_eq!(
        report["issues"],
        json!([{"record": 2, "kind": "existing_bottle"}])
    );
    let after: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    assert_eq!(before, after, "re-preview must not write");
    use sqlx::Row;
    let row = sqlx::query(
        "SELECT lower(hex(b.id)) AS bottle_id, lower(hex(r.id)) AS release_id,
                r.brand, r.name, b.capacity_ml, b.remaining_ml, b.status, b.purchase_date,
                b.cost_minor, b.currency, b.location, r.notes, b.revision
         FROM bottle b JOIN release r ON r.id = b.release_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for (field, expected) in [
        ("bottle_id", "10112233445546778899aabbccddeeff"),
        ("release_id", "00112233445546778899aabbccddeeff"),
        ("brand", "Synthetic brand"),
        ("name", "Synthetic rye"),
        ("status", "opened"),
        ("purchase_date", "2024-01-02"),
        ("currency", "USD"),
        ("location", "Synthetic shelf"),
        ("notes", "First line\nsecond, quoted line"),
    ] {
        assert_eq!(row.get::<String, _>(field), expected, "{field}");
    }
    assert_eq!(row.get::<i64, _>("capacity_ml"), 750);
    assert_eq!(row.get::<i64, _>("remaining_ml"), 500);
    assert_eq!(row.get::<i64, _>("cost_minor"), 12345);
    assert_eq!(row.get::<i64, _>("revision"), 1);
    let counts: (i64, i64) =
        sqlx::query_as("SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM bottle)")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(counts, (1, 1));
    let release_fields: (String, i64, i64, String) =
        sqlx::query_as("SELECT type, age_years, abv_bp, batch FROM release")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(release_fields, ("Rye".into(), 12, 4750, "Batch 1".into()));
}

#[tokio::test]
async fn native_photo_lost_reply_requires_fresh_session_and_read_after_restart() {
    legacy_ui!(native native_photo_lost_reply_requires_fresh_session_and_read_after_restart);
    const PHOTO: &str = "/owner/photo";
    const BOTTLE: &str = "00000000000000000000000000000000";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
         VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 1, 1);
    encoder
        .add_text_chunk("Comment".into(), "synthetic".into())
        .unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[42]).unwrap();
    writer.finish().unwrap();
    let expected = crate::media::PhotoProcessor::default()
        .prepare(png.clone())
        .await
        .unwrap();

    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let page = service
        .call(read("/owner", Some(&old_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let html = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let old_csrf = std::str::from_utf8(&html)
        .unwrap()
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    let photo_read = |cookie: &str, csrf: &str| {
        Request::get(PHOTO)
            .header(header::HOST, HOST)
            .header(header::COOKIE, cookie)
            .header("x-caskhead-csrf", csrf)
            .header("x-caskhead-bottle", BOTTLE)
            .body(Body::empty())
            .unwrap()
    };
    let photo_write = |cookie: &str, csrf: &str| {
        Request::post(PHOTO)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "image/png")
            .header("x-caskhead-csrf", csrf)
            .header("x-caskhead-bottle", BOTTLE)
            .header("x-caskhead-revision", "1")
            .body(Body::from(png.clone()))
            .unwrap()
    };
    let empty = service
        .call(photo_read(&old_cookie, &old_csrf))
        .await
        .unwrap();
    assert_eq!(empty.status(), StatusCode::NO_CONTENT);
    assert_eq!(empty.headers()["x-caskhead-revision"], "1");
    let saved = service
        .call(photo_write(&old_cookie, &old_csrf))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // The handler committed, but the client did not receive or act on its reply.
    // Revocation cannot roll back an already admitted write.
    drop(saved);
    drop(first);
    for request in [
        photo_read(&old_cookie, &old_csrf),
        photo_write(&old_cookie, &old_csrf),
    ] {
        assert_eq!(
            service.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let second = DesktopAccess::new().unwrap();
    let new_cookie = format!("{COOKIE}={}", second.credential());
    let service = TowerToHyperService::new(second.router(8080, &pool).unwrap());
    for request in [
        photo_read(&old_cookie, &old_csrf),
        photo_write(&old_cookie, &old_csrf),
    ] {
        assert_eq!(
            service.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let page = service
        .call(read("/owner", Some(&new_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let html = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let new_csrf = std::str::from_utf8(&html)
        .unwrap()
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    for request in [
        photo_read(&new_cookie, &old_csrf),
        photo_write(&new_cookie, &old_csrf),
    ] {
        assert_eq!(
            service.call(request).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
    }
    let photo = service
        .call(photo_read(&new_cookie, new_csrf))
        .await
        .unwrap();
    assert_eq!(photo.status(), StatusCode::OK);
    assert_eq!(photo.headers()[header::CONTENT_TYPE], "image/png");
    assert_eq!(photo.headers()["x-caskhead-revision"], "2");
    let body = to_bytes(photo.into_body(), crate::media::MAX_PHOTO_BYTES)
        .await
        .unwrap();
    assert_eq!(body.as_ref(), expected.png());
    let count: (i64,) = sqlx::query_as("SELECT count(*) FROM photo")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count.0, 1, "restart must not replay the write");
}

#[tokio::test]
async fn native_set_link_lost_reply_survives_restart_without_replay() {
    legacy_ui!(native native_set_link_lost_reply_survives_restart_without_replay);
    const SET: &str = "aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa";
    const OTHER_SET: &str = "bbbbbbbbbbbb4bbb8bbbbbbbbbbbbbbb";
    const BOTTLE: &str = "00000000000000000000000000000000";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Synthetic release');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location)
         VALUES(zeroblob(16),zeroblob(16),700,700,'sealed','Synthetic shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let first = DesktopAccess::new().unwrap();
    let unused = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let unused_cookie = format!("{COOKIE}={}", unused.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let unused_service = TowerToHyperService::new(unused.router(8080, &pool).unwrap());
    let mut tokens = Vec::new();
    for (router, cookie) in [(&service, &old_cookie), (&unused_service, &unused_cookie)] {
        let response = router
            .call(read("/owner/sets", Some(cookie)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        tokens.push(
            html.split_once("data-csrf=\"")
                .unwrap()
                .1
                .split('"')
                .next()
                .unwrap()
                .to_owned(),
        );
    }
    let save = |cookie: &str, body: serde_json::Value| {
        Request::post("/owner/sets")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let create = serde_json::json!({"action":"create", "csrf":tokens[0], "confirm":true,
        "set":SET, "name":"Synthetic set", "labels":["First", "Second"]});
    assert_eq!(
        service
            .call(save(&old_cookie, create))
            .await
            .unwrap()
            .status(),
        StatusCode::CREATED
    );
    let link = serde_json::json!({"action":"link", "csrf":tokens[0], "confirm":true,
        "set":SET, "revision":"1", "position":1, "bottle":BOTTLE,
        "bottle_revision":"1", "release_revision":"1"});
    let saved = service.call(save(&old_cookie, link)).await.unwrap();
    assert_eq!(saved.status(), StatusCode::NO_CONTENT);
    // The link committed, but its response was lost to the native client.
    drop(saved);
    drop(service);
    drop(unused_service);
    drop(first);
    drop(unused);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let fresh_cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    let detail = format!("/owner/sets/{SET}");
    for cookie in [&old_cookie, &unused_cookie] {
        assert_eq!(
            service
                .call(read(&detail, Some(cookie)))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    // This unused token belongs to the old session, not the fresh one. Use a
    // different proposed set so this authorization check never replays the link.
    let rejected = serde_json::json!({"action":"create", "csrf":tokens[1], "confirm":true,
        "set":OTHER_SET, "name":"Must not save", "labels":["Slot"]});
    assert_eq!(
        service
            .call(save(&fresh_cookie, rejected))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let index = service
        .call(read("/owner/sets", Some(&fresh_cookie)))
        .await
        .unwrap();
    assert_eq!(index.status(), StatusCode::OK);
    let body = to_bytes(index.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains(&format!("/owner/sets/{SET}")));
    assert!(html.contains(&format!(
        r#"Synthetic set</a><p>1 of 2 filled</p><p class="bottle-id">Set ID: {SET}</p>"#
    )));
    assert!(!html.contains(OTHER_SET));
    let response = service
        .call(read(&detail, Some(&fresh_cookie)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains(NATIVE_ROOT));
    assert!(html.contains(r#"<script defer src="/owner/draft-links.js"></script>"#));
    assert!(html.contains(r#"<script type="module" src="/owner/sets.js"></script>"#));
    assert!(html.contains(r#"<template id="draft-links-template">"#));
    assert!(html.contains(&format!("data-set=\"{SET}\" data-revision=\"2\"")));
    assert!(html.contains(&format!(
        r#"<p hidden id="check"><a href="{detail}">Check saved set</a></p>"#
    )));
    assert!(html.contains("1 of 2 filled · Revision 2"));
    assert!(html.contains(r#"1. First</strong> <span class="ledger-choice-detail">Synthetic release · Synthetic shelf</span>"#));
    assert!(html.contains(&format!(
        r#"aria-describedby="bottle-ref-0" data-bottle="{BOTTLE}""#
    )));
    assert!(html.contains(r#"<summary id="bottle-ref-0">Bottle ID: …000000</summary>"#));
    assert!(html.contains(r#"2. Second</strong> <span class="ledger-choice-detail">Empty</span>"#));
    let rows: Vec<(i64, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT position, bottle_id FROM slot WHERE set_id = x'aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa' ORDER BY position",
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(rows, vec![(1, Some(vec![0; 16])), (2, None)]);
    let counts: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM collectible_set), (SELECT count(*) FROM slot WHERE bottle_id IS NOT NULL)",
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(
        counts,
        (1, 1),
        "restart and readback must not replay the link"
    );
}

#[tokio::test]
async fn native_barcode_lost_reply_survives_restart_for_phone_choices() {
    legacy_ui!(native native_barcode_lost_reply_survives_restart_for_phone_choices);
    use crate::application::phone_credentials::PhoneSessions;
    use crate::web::{lan_address::LanAddress, phone_router_with_entry};
    use axum::extract::ConnectInfo;
    use std::{net::SocketAddr, sync::Arc};
    use tokio::sync::Mutex;

    const RELEASE: &str = "00000000000000000000000000000000";
    const CODE: &str = r#"{"format":"EAN_8","digits":"00000116"}"#;
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name, brand) VALUES (zeroblob(16), 'Synthetic rye', 'Synthetic brand');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
         VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed');",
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
    let page = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&page).unwrap();
    assert!(html.contains(&format!(r#"data-barcode="{RELEASE}" data-revision="1""#)));
    let old_csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    let save = |cookie: &str, csrf: &str| {
        let body = serde_json::json!({
            "csrf": csrf, "confirm": true, "release": RELEASE, "revision": "1",
            "format": "EAN_8", "digits": "00000116", "package_ml": 750
        });
        Request::post("/owner/barcode")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let saved = service.call(save(&old_cookie, &old_csrf)).await.unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // The handler completed successfully, but the native client lost the reply.
    drop(saved);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let new_cookie = format!("{COOKIE}={}", fresh.credential());
    let native = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    for request in [
        read(COLLECTION, Some(&old_cookie)),
        save(&old_cookie, &old_csrf),
    ] {
        assert_eq!(
            native.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        native
            .call(save(&new_cookie, &old_csrf))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let page = native
        .call(read("/owner", Some(&new_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    assert!(
        !std::str::from_utf8(&page)
            .unwrap()
            .contains("/owner/pair/challenge")
    );
    for request in [
        read("/mobile", Some(&new_cookie)),
        read("/owner/pair.js", Some(&new_cookie)),
        submit(
            "/owner/pair/challenge",
            ORIGIN,
            Some(&new_cookie),
            String::new(),
        ),
        submit("/pair/redeem", ORIGIN, Some(&new_cookie), String::new()),
        submit("/scan/choices", ORIGIN, Some(&new_cookie), String::new()),
    ] {
        assert_eq!(
            native.call(request).await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
    }

    // Explicitly opt into a separate phone router and pair a synthetic peer.
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let peer: SocketAddr = "192.168.1.20:12345".parse().unwrap();
    let mut sessions = PhoneSessions::default();
    let pin = sessions.challenge().unwrap();
    let credentials = sessions.redeem(peer.ip(), pin.digits()).unwrap();
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let phone_cookie = format!("caskhead_phone={}", hex(credentials.token()));
    let phone_csrf = hex(credentials.csrf());
    let phone = TowerToHyperService::new(phone_router_with_entry(
        address.clone(),
        Arc::new(Mutex::new(sessions)),
        &pool,
    ));
    let paired_post = |path, body: String| {
        Request::post(path)
            .header(header::HOST, address.host())
            .header(header::ORIGIN, address.origin())
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::COOKIE, &phone_cookie)
            .header("x-caskhead-csrf", &phone_csrf)
            .extension(ConnectInfo(peer))
            .body(Body::from(body))
            .unwrap()
    };
    let response = phone
        .call(paired_post("/scan/choices", CODE.into()))
        .await
        .unwrap();
    let private_check = serde_json::json!({
        "csrf": phone_csrf, "release": RELEASE, "format": "EAN_8", "digits": "00000116",
        "package_ml": 750
    });
    assert_eq!(
        phone
            .call(paired_post(barcode::CHECK, private_check.to_string()))
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let choices: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        choices,
        serde_json::json!({
            "gtin14": "00000000000116", "choices": [{
                "release": RELEASE, "revision": "1", "name": "Synthetic rye",
                "brand": "Synthetic brand", "package_ml": 750
            }]
        })
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM barcode")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1, "restart and readback must not replay the save");
}

#[tokio::test]
async fn native_add_another_lost_reply_survives_restart_without_duplicate_or_overwrite() {
    legacy_ui!(native native_add_another_lost_reply_survives_restart_without_duplicate_or_overwrite);
    const RELEASE: &str = "00000000000000000000000000000000";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location)
         VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed', 'Original shelf');",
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
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains(&format!(r#"data-release="{RELEASE}" data-revision="1""#)));
    let template = html
        .split_once(r#"<template id="another">"#)
        .unwrap()
        .1
        .split_once("</template>")
        .unwrap()
        .0;
    let field = |name: &str| {
        template
            .split_once(&format!("name=\"{name}\" value=\""))
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .to_owned()
    };
    let old_csrf = field("csrf");
    let draft = field("draft");
    assert_eq!(draft.len(), 32);
    let write = |cookie: &str, csrf: &str, location: &str| {
        let body = serde_json::json!({
            "csrf": csrf, "draft": draft, "confirm": true,
            "release": RELEASE, "revision": "1", "capacity_ml": 750,
            "location": location, "purchase_date": "2024-01-02",
            "cost_minor": "4200", "currency": "USD"
        });
        Request::post("/owner/new")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let saved = service
        .call(write(&old_cookie, &old_csrf, "New shelf"))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // The server committed, but the native client never observed the reply.
    drop(saved);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let second = DesktopAccess::new().unwrap();
    let new_cookie = format!("{COOKIE}={}", second.credential());
    let service = TowerToHyperService::new(second.router(8080, &pool).unwrap());
    assert_eq!(
        service
            .call(read(COLLECTION, Some(&old_cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let page = service
        .call(read(COLLECTION, Some(&new_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    let saved_id = format!("Bottle ID: {draft}");
    assert_eq!(html.matches(&saved_id).count(), 1);
    let added_card = html
        .split(r#"<li class="bottle-card">"#)
        .filter_map(|part| part.split_once("</li>"))
        .map(|(card, _)| card)
        .find(|card| card.contains(&saved_id))
        .unwrap();
    assert!(added_card.contains(&format!("Release ID: {RELEASE}")));
    assert!(added_card.contains("Location: New shelf"));
    let new_csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let repeated = service
        .call(write(&new_cookie, new_csrf, "Overwrite attempt"))
        .await
        .unwrap();
    assert_eq!(repeated.status(), StatusCode::CONFLICT);
    type PurchaseRow = (
        String,
        i64,
        i64,
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
    );
    let rows: Vec<PurchaseRow> = sqlx::query_as(
        "SELECT lower(hex(id)), capacity_ml, remaining_ml, location, purchase_date, cost_minor, currency
         FROM bottle ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    let original = rows.iter().find(|row| row.0 == RELEASE).unwrap();
    assert_eq!(
        (original.1, original.2, original.3.as_str()),
        (700, 700, "Original shelf")
    );
    let added = rows.iter().find(|row| row.0 == draft).unwrap();
    assert_eq!(
        (
            added.1,
            added.2,
            added.3.as_str(),
            added.4.as_deref(),
            added.5,
            added.6.as_deref()
        ),
        (
            750,
            750,
            "New shelf",
            Some("2024-01-02"),
            Some(4200),
            Some("USD")
        )
    );
}

#[tokio::test]
async fn native_tasting_lost_reply_survives_restart_and_archive() {
    legacy_ui!(native native_tasting_lost_reply_survives_restart_and_archive);
    const BOTTLE: &str = "00000000000000000000000000000000";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status)
         VALUES (zeroblob(16), zeroblob(16), 700, 700, 'sealed');",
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
    let page = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&page).unwrap();
    assert!(html.contains(NATIVE_ROOT));
    assert!(html.contains(r#"<script type="module" src="/owner/tasting.js"></script>"#));
    let draft = html
        .split_once(&format!(
            r#"data-tasting="{BOTTLE}" data-revision="1" data-draft=""#
        ))
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let csrf = |page: &[u8]| {
        std::str::from_utf8(page)
            .unwrap()
            .split_once("name=\"csrf\" value=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .to_owned()
    };
    let old_csrf = csrf(&page);
    let post = |path: &str, cookie: &str, body: serde_json::Value| {
        Request::post(path)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let tasting = |csrf: &str| {
        serde_json::json!({
            "csrf": csrf, "confirm": true, "draft": draft, "bottle": BOTTLE,
            "revision": "1", "date": "2024-02-29", "rating": "0",
            "nose": "Synthetic oak", "palate": "Synthetic fruit", "finish": "Long",
            "notes": "Synthetic note", "tags": ["Oak"]
        })
    };
    let history = |cookie: &str, csrf: &str, revision: &str| {
        Request::get("/owner/tastings")
            .header(header::HOST, HOST)
            .header(header::COOKIE, cookie)
            .header("x-caskhead-csrf", csrf)
            .header("x-caskhead-bottle", BOTTLE)
            .header("x-caskhead-revision", revision)
            .body(Body::empty())
            .unwrap()
    };
    let saved = service
        .call(post("/owner/tastings", &old_cookie, tasting(&old_csrf)))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // The server committed, but the native client did not observe the reply.
    drop(saved);
    // A deliberate replay probe must not create or replace the saved note.
    let mut replay = tasting(&old_csrf);
    replay["notes"] = "Unwanted replacement".into();
    assert_eq!(
        service
            .call(post("/owner/tastings", &old_cookie, replay))
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    let archive = serde_json::json!({
        "csrf": old_csrf, "confirm": true, "bottle": BOTTLE, "revision": "1", "action": "archive"
    });
    let archived = service
        .call(post("/owner/archive", &old_cookie, archive))
        .await
        .unwrap();
    assert_eq!(archived.status(), StatusCode::SEE_OTHER);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let second = DesktopAccess::new().unwrap();
    let new_cookie = format!("{COOKIE}={}", second.credential());
    let service = TowerToHyperService::new(second.router(8080, &pool).unwrap());
    for request in [
        history(&old_cookie, &old_csrf, "2"),
        post("/owner/tastings", &old_cookie, tasting(&old_csrf)),
    ] {
        assert_eq!(
            service.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let page = service
        .call(read(COLLECTION, Some(&new_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    assert!(
        !std::str::from_utf8(&page)
            .unwrap()
            .contains("data-tasting-history=")
    );
    let new_csrf = csrf(&page);
    let filters = serde_json::json!({
        "csrf": new_csrf, "search": "", "kind": "", "location": "", "tag": "",
        "status": "", "sort": "name", "archived": true
    });
    let applied = service
        .call(post("/owner/filters", &new_cookie, filters))
        .await
        .unwrap();
    assert_eq!(applied.status(), StatusCode::SEE_OTHER);
    let page = service
        .call(read(COLLECTION, Some(&new_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&page).unwrap();
    assert!(html.contains(r#"<script type="module" src="/owner/tasting-history.js"></script>"#));
    assert!(html.contains("Archived · Sealed"));
    assert!(html.contains(&format!("Bottle ID: {BOTTLE}")));
    assert!(html.contains(&format!(
        r#"data-tasting-history="{BOTTLE}" data-revision="2""#
    )));
    assert!(!html.contains("data-tasting="));
    assert!(!html.contains(draft) && !html.contains("Synthetic note"));
    for (token, revision, expected) in [
        (&old_csrf, "2", StatusCode::FORBIDDEN),
        (&new_csrf, "1", StatusCode::CONFLICT),
    ] {
        for request in [
            history(&new_cookie, token, revision),
            post("/owner/tastings", &new_cookie, tasting(token)),
        ] {
            assert_eq!(service.call(request).await.unwrap().status(), expected);
        }
    }
    let response = service
        .call(history(&new_cookie, &new_csrf, "2"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let actual: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        actual,
        serde_json::json!({"notes": [{
            "id": draft, "date": "2024-02-29", "rating": "0.0", "nose": "Synthetic oak",
            "palate": "Synthetic fruit", "finish": "Long", "notes": "Synthetic note", "tags": ["oak"]
        }], "more": false})
    );
    let count: (i64,) = sqlx::query_as("SELECT count(*) FROM tasting")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count.0, 1);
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

#[tokio::test]
async fn native_flight_draw_lost_reply_survives_restart_without_redraw() {
    legacy_ui!(native native_flight_draw_lost_reply_survives_restart_without_redraw);
    const INDEX: &str = "/owner/saved-flights";
    const SETUP: &str = "/owner/flights";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name) VALUES
         (x'00000000000000000000000000000001', 'Synthetic North'),
         (x'00000000000000000000000000000002', 'Synthetic South');
         INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status, location) VALUES
         (x'00000000000000000000000000000001', x'00000000000000000000000000000001', 700, 500, 'opened', 'North shelf'),
         (x'00000000000000000000000000000002', x'00000000000000000000000000000002', 700, 400, 'opened', 'South shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let page = service.call(read(SETUP, Some(&old_cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&page).unwrap();
    assert!(html.contains(NATIVE_ROOT));
    let value = |attribute| {
        html.split_once(attribute)
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
    };
    let csrf = value("data-csrf=\"");
    let id = value("data-draft=\"");
    let host = format!("{SETUP}/{id}");
    let sheet = format!("{host}/sheet");
    assert!(html.contains(&format!(r#"href="{host}">Check for this private flight"#)));
    let request = Request::post(SETUP)
        .header(header::HOST, HOST)
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, &old_cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({
                "csrf": csrf, "draft": id, "count": 2, "confirm": true,
                "search": "", "kind": null, "location": null, "tag": null
            })
            .to_string(),
        ))
        .unwrap();
    let saved = service.call(request).await.unwrap();
    assert_eq!(saved.status(), StatusCode::CREATED);
    // The server committed, but the successful response never reached the client.
    drop(saved);
    let order: Vec<(i64, String)> =
        sqlx::query_as("SELECT slot, lower(hex(bottle_id)) FROM flight_item ORDER BY slot")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(order.len(), 2);
    assert_eq!(order[0].0, 1);
    assert_eq!(order[1].0, 2);
    assert_ne!(order[0].1, order[1].1);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    for path in [INDEX, host.as_str(), sheet.as_str()] {
        assert_eq!(
            service
                .call(read(path, Some(&old_cookie)))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let page = service.call(read(INDEX, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert_eq!(page.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert_eq!(html.matches(&format!("href=\"{host}\"")).count(), 1);
    assert!(html.contains(&format!(">Open private flight {id}</a>")));
    let page = service.call(read(&host, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    for (slot, bottle) in &order {
        let (name, location) = match bottle.as_str() {
            "00000000000000000000000000000001" => ("Synthetic North", "North shelf"),
            "00000000000000000000000000000002" => ("Synthetic South", "South shelf"),
            _ => panic!("unexpected bottle in draw"),
        };
        let (_, row) = html
            .split_once(&format!(
                r#"<tr><th scope="row">{slot}</th><td class="purchase-values">{name}"#
            ))
            .unwrap();
        let row = row.split_once("</tr>").unwrap().0;
        assert!(row.contains(&format!(
            r#"<summary>Bottle ID: …{}</summary><p class="bottle-id">Bottle ID: {bottle}</p>"#,
            &bottle[26..]
        )));
        assert!(row.ends_with(&format!(r#"<td class="purchase-values">{location}</td>"#)));
    }
    let page = service.call(read(&sheet, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    for secret in [
        id,
        "Synthetic North",
        "Synthetic South",
        "North shelf",
        "South shelf",
        order[0].1.as_str(),
        order[1].1.as_str(),
        csrf,
    ] {
        assert!(!html.contains(secret));
    }
    assert_eq!(html.matches("Not scored</td>").count(), 2);
    let after: Vec<(i64, String)> =
        sqlx::query_as("SELECT slot, lower(hex(bottle_id)) FROM flight_item ORDER BY slot")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(after, order);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM flight")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}
