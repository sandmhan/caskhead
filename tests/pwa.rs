//! Synthetic requests against separate listeners. Never log page bodies or cookies.
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, header},
};
use caskhead::web::{self, lan_address::LanAddress};
use hyper::service::Service;
use hyper_util::service::TowerToHyperService;

async fn asset(router: &Router, host: &str, path: &str, mime: &str, wrong_host: u16) -> Vec<u8> {
    let service = TowerToHyperService::new(router.clone());
    for (request, authority, expected) in [
        (Request::get(path), "other.invalid", wrong_host),
        (Request::get(format!("{path}?x=1")), host, 400),
        (Request::get(format!("http://{host}{path}")), host, 400),
        (Request::post(path), host, 405),
        (Request::get(path), host, 200),
    ] {
        let request = request
            .header(header::HOST, authority)
            .header(header::ORIGIN, format!("http://{host}"))
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::empty())
            .unwrap();
        let response = service.call(request).await.unwrap();
        assert_eq!(response.status(), expected);
        let headers = response.headers();
        assert!(!headers.contains_key(header::SET_COOKIE));
        assert!(!headers.contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN));
        if expected == 200 {
            assert_eq!(headers[header::CACHE_CONTROL], "no-store");
            assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
            assert_eq!(headers[header::CONTENT_TYPE], mime);
            return to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap()
                .to_vec();
        }
    }
    unreachable!()
}

#[tokio::test]
async fn public_install_assets_are_static_guarded_and_listener_specific() {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let owner = web::owner_router(8080, &pool).unwrap();
    let address = LanAddress::parse("192.168.1.10", 8081).unwrap();
    let phone = web::phone_router(address.clone(), Default::default());
    let owner_host = "127.0.0.1:8080";
    for (router, host, denied, manifest, prefix, id, start, name) in [
        (
            &owner,
            owner_host,
            400,
            "/owner/app.webmanifest",
            "/owner/icon-",
            "/owner/",
            "/owner/login",
            "Caskhead",
        ),
        (
            &phone,
            address.host(),
            403,
            "/mobile.webmanifest",
            "/mobile-icon-",
            "/mobile",
            "/mobile",
            "Caskhead Capture",
        ),
    ] {
        let bytes = asset(router, host, manifest, "application/manifest+json", denied).await;
        let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(doc["id"], id);
        assert_eq!(doc["scope"], id.trim_end_matches('/'));
        assert_eq!(doc["start_url"], start);
        assert_eq!(doc["name"], name);
        assert_eq!(doc["display"], "standalone");
        assert_eq!(doc["theme_color"], "#263b32");
        assert_eq!(doc["background_color"], "#fbf6eb");
        for size in [180_u32, 192, 512] {
            let path = format!("{prefix}{size}.png");
            let png = asset(router, host, &path, "image/png", denied).await;
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(png[16..20], size.to_be_bytes());
            assert_eq!(png[20..24], size.to_be_bytes());
            if size != 180 {
                assert!(doc["icons"].as_array().unwrap().iter().any(|icon| {
                    icon["src"] == path
                        && icon["sizes"] == format!("{size}x{size}")
                        && icon["type"] == "image/png"
                        && icon["purpose"] == "any"
                }));
            }
        }
    }
    for (router, host, path) in [
        (&phone, address.host(), "/owner/app.webmanifest"),
        (&phone, address.host(), "/owner/icon-192.png"),
        (&owner, owner_host, "/mobile.webmanifest"),
        (&owner, owner_host, "/mobile-icon-192.png"),
    ] {
        let request = Request::get(path)
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap();
        let response = TowerToHyperService::new(router.clone())
            .call(request)
            .await
            .unwrap();
        assert_eq!(response.status(), 404);
    }
}
