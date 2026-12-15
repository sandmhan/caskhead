//! N01 / F18: filtered print privacy and whole-inventory dashboard over loopback.
//! The caller supplies the synthetic drill collection with Shelf North already applied.
use super::{Server, offline_assets};

/// Check the views after the duplicate-skip step, and again after restart and re-filtering.
pub(super) async fn check(server: &Server, cookie: &str) {
    let collection = server.send("GET /owner/collection", cookie, "", 200).await;
    assert!(collection.contains("<h2>Synthetic North</h2>"));
    assert!(!collection.contains("<h2>Synthetic South</h2>"));
    let version = collection
        .split_once("data-filter-version=\"")
        .expect("collection filter version")
        .1
        .split_once('"')
        .expect("terminated filter version")
        .0;
    assert!(!version.is_empty() && version.bytes().all(|b| b.is_ascii_digit()));
    assert!(collection.contains(&format!(
        "href=\"/owner/print/{version}\">Print catalog</a>"
    )));

    let print = server
        .send(&format!("GET /owner/print/{version}"), cookie, "", 200)
        .await;
    let html = print.split_once("\r\n\r\n").unwrap().1;
    assert!(html.contains("<h1>Printable catalog</h1>"));
    assert!(html.contains("<p>1 matching bottle.</p>"));
    assert!(html.contains("Synthetic North"));
    for private in [
        "Synthetic South",
        "1250",
        "12.50",
        "USD",
        "Shelf North",
        "Shelf South",
        "Synthetic private memo",
    ] {
        assert!(!html.contains(private), "print leaked {private}");
    }
    assert_eq!(
        offline_assets::check(server, &print).await,
        ["/owner/history.js", "/owner/print.css"]
    );

    let dashboard = server.send("GET /owner/dashboard", cookie, "", 200).await;
    assert!(dashboard.contains("<h1>Collection dashboard</h1>"));
    assert!(dashboard.contains(r#"scope="row">Total</th><td>2</td>"#));
    assert_eq!(
        offline_assets::check(server, &dashboard).await,
        ["/owner/collection.css", "/owner/history.js"]
    );
}
