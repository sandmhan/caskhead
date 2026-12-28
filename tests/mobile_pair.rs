//! Public pairing assets are served only for the configured phone Host.
use caskhead::web::{self, lan_address::LanAddress};
use std::net::SocketAddr;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

#[path = "owner/ui_process.rs"]
mod ui_process;
use ui_process::{legacy_ui, ui_subprocess};

const ENTRY_ASSETS: [&str; 4] = [
    "/mobile-entry.css",
    "/mobile-jpeg.js",
    "/mobile-convert.js",
    "/mobile-entry.js",
];

async fn get(addr: SocketAddr, path: &str, host: &str, status: u16) -> String {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(
        head.starts_with(&format!("HTTP/1.1 {status} ")),
        "expected {status}"
    );
    assert!(!head.contains("set-cookie:"));
    assert!(!head.contains("access-control-allow-origin:"));
    if status == 404 {
        // Missing routes have the framework's empty default response.
        assert!(body.is_empty());
        return String::new();
    }
    for required in [
        "cache-control: no-store",
        "referrer-policy: no-referrer",
        "x-content-type-options: nosniff",
        "default-src 'none'",
        "frame-ancestors 'none'",
        "base-uri 'none'",
        "form-action 'none'",
    ] {
        assert!(head.contains(required), "missing {required}");
    }
    if status == 200 {
        if path == "/mobile" {
            assert!(head.contains("content-type: text/html"));
            assert!(head.contains("script-src 'self'"));
            assert!(head.contains("connect-src 'self'"));
            assert!(head.contains("manifest-src 'self'"));
            assert!(head.contains("img-src 'self'"));
            assert!(body.contains(r#"rel="manifest" href="/mobile.webmanifest""#));
            assert!(body.contains(r#"rel="apple-touch-icon" href="/mobile-icon-180.png""#));
            assert_eq!(
                head.contains("style-src 'self'"),
                body.contains("mobile-entry.css")
            );
            assert!(!head.contains("unsafe-inline"));
        } else if path == "/mobile-entry.css" {
            assert!(head.contains("content-type: text/css"));
        } else {
            assert!(head.contains("content-type: text/javascript"));
            if path == "/mobile-entry.js" {
                assert_eq!(
                    body,
                    concat!(
                        include_str!("../src/web/price.js"),
                        "\n",
                        include_str!("../src/web/label-review.js"),
                        "\n",
                        include_str!("../src/web/mobile-entry.js")
                    )
                );
            }
        }
    } else {
        assert!(body.is_empty());
    }
    body.to_owned()
}

#[tokio::test]
async fn pairing_assets_are_host_bound_and_public_without_granting_access() {
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let host = address.host();
    let router = web::phone_router(address.clone(), Default::default());
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    for path in ["/mobile", "/mobile-pair.js"] {
        get(addr, path, "untrusted.invalid", 403).await;
        get(addr, path, &format!("{host}\r\nHost: {host}"), 403).await;
        get(addr, &format!("{path}?pin=x"), host, 400).await;
        get(addr, &format!("http://{host}{path}"), host, 400).await;
    }
    let page = get(addr, "/mobile", host, 200).await;
    assert!(page.contains("src=\"/mobile-pair.js\""));
    assert!(page.contains("<template id=\"pairing-template\">"));
    assert!(!page.contains("/owner"));
    assert!(!page.contains("mobile-entry"));
    for path in ENTRY_ASSETS {
        assert!(!page.contains(path));
        get(addr, path, host, 404).await;
    }
    let script = get(addr, "/mobile-pair.js", host, 200).await;
    assert!(script.contains("/pair/redeem"));
    assert!(!script.contains("node:test"));
    stop.send(()).unwrap();
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn entry_router_alone_serves_the_inert_form_and_host_bound_assets() {
    if ui_subprocess(
        module_path!(),
        "entry_router_alone_serves_the_inert_form_and_host_bound_assets",
        None,
    ) {
        return;
    }
    check_entry_router(cfg!(feature = "owner-ui")).await;
}

#[tokio::test]
async fn legacy_phone_entry_keeps_its_original_choice_form() {
    legacy_ui!(legacy_phone_entry_keeps_its_original_choice_form);
    check_entry_router(false).await;
}

async fn check_entry_router(redesign: bool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let host = address.host();
    let router = web::phone_router_with_entry(address.clone(), Default::default(), &pool);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let page = get(addr, "/mobile", host, 200).await;
    assert!(page.contains("<template id=\"mobile-entry\">"));
    assert_eq!(
        page.contains(r#"<select id="phone-entry-choice" data-explicit-choice>"#),
        redesign
    );
    assert!(page.contains("id=\"phone-entry-camera-file\""));
    assert!(!page.contains("data-label-reader"));
    assert!(page.contains("href=\"/mobile-entry.css\""));
    assert!(!page.contains("/owner"));
    for path in [
        "/owner/dashboard",
        "/owner/collection",
        "/owner/ui/assets/owner.js",
        "/owner/ui/collection/1",
        "/owner/print/0",
        "/owner/print.css",
        "/owner/flights",
        "/owner/flights.js",
        "/owner/infinity",
        "/owner/infinity.js",
        "/owner/sets",
        "/owner/sets.js",
        "/owner/import",
        "/owner/import.js",
        "/owner/import/preview",
        "/owner/import/commit",
        "/owner/sets/page/2",
        "/owner/sets/00112233445546778899aabbccddeeff",
        "/owner/sets/00112233445546778899aabbccddeeff/page/2",
        "/owner/infinity/page/2",
        "/owner/infinity/00112233445546778899aabbccddeeff",
        "/owner/infinity/00112233445546778899aabbccddeeff/1/1/2",
        "/owner/flight-actions.js",
        "/owner/flights/change",
        "/owner/flights/00112233445546778899aabbccddeeff/results",
        "/owner/flights/00112233445546778899aabbccddeeff",
        "/owner/flights/00112233445546778899aabbccddeeff/sheet",
        "/owner/wishlist",
        "/owner/wishlist.js",
        "/owner/convert.js",
    ] {
        get(addr, path, host, 404).await;
    }
    let mut remaining = page.as_str();
    for path in [
        "/mobile-jpeg.js",
        "/mobile-convert.js",
        "/mobile-entry.js",
        "/mobile-pair.js",
    ] {
        let tag = format!("<script defer src=\"{path}\"></script>");
        remaining = remaining.split_once(tag.as_str()).unwrap().1;
    }
    for path in ENTRY_ASSETS {
        get(addr, path, "untrusted.invalid", 403).await;
        get(addr, &format!("{path}?draft=x"), host, 400).await;
        assert!(!get(addr, path, host, 200).await.is_empty());
    }
    stop.send(()).unwrap();
    task.await.unwrap().unwrap();
}
