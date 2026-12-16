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
        "/owner",
        "/owner/disconnected",
        "/owner/form.js",
    ] {
        let reply = service.call(read(path, None)).await.unwrap();
        assert_eq!(reply.status(), StatusCode::UNAUTHORIZED);
        assert!(!reply.headers().contains_key(header::SET_COOKIE));
    }
    for cookie in [None, Some(cookie.as_str())] {
        // The guard covers the fallback as well as registered routes.
        let denied = if cookie.is_some() {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::UNAUTHORIZED
        };
        let login = service.call(read("/owner/login", cookie)).await.unwrap();
        assert_eq!(login.status(), denied);
        assert!(!login.headers().contains_key(header::SET_COOKIE));
        let reply = service
            .call(submit(
                "/owner/login",
                ORIGIN,
                cookie,
                "token=unused".into(),
            ))
            .await
            .unwrap();
        assert_eq!(reply.status(), denied);
        assert!(!reply.headers().contains_key(header::SET_COOKIE));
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
    }
    let logout = service
        .call(submit("/owner/logout", ORIGIN, Some(&cookie), valid))
        .await
        .unwrap();
    assert_eq!(logout.status(), StatusCode::SEE_OTHER);
    assert_eq!(logout.headers()[header::LOCATION], "/owner/disconnected");
    let closed = service
        .call(read("/owner/disconnected", Some(&cookie)))
        .await
        .unwrap();
    assert_eq!(closed.status(), StatusCode::UNAUTHORIZED);
    let body = to_bytes(closed.into_body(), 4096).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains("Desktop disconnected"));
    assert!(!html.contains("/owner/login") && !html.contains(csrf));
    assert_eq!(
        service
            .call(read(COLLECTION, Some(&cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );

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
