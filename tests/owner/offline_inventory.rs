//! N01 (#18, #7): verify the owner collection's script and stylesheet dependencies over loopback.
use super::{Server, csrf_value, drill_purchases, offline_assets};
use serde_json::json;

const COLLECTION: &str = "GET /owner/collection";
const BASE: &[&str] = &[
    "/owner/app.webmanifest",
    "/owner/icon-180.png",
    "/owner/bottle-id.js",
    "/owner/christmas.css",
    "/owner/christmas.js",
    "/owner/collection.css",
    "/owner/convert.js",
    "/owner/draft-links.js",
    "/owner/filters.js",
    "/owner/history.js",
    "/owner/wish.js",
    "/owner/wishlist.js",
];
const WITH_BOTTLES: &[&str] = &[
    "/owner/archive.js",
    "/owner/photo.js",
    "/owner/retirement.js",
    "/owner/tasting-history.js",
];
const WITH_ACTIVE_RELEASES: &[&str] = &["/owner/barcode.js", "/owner/new.js", "/owner/release.js"];
const WITH_ACTIVE_BOTTLES: &[&str] = &[
    "/owner/acquisition.js",
    "/owner/contents.js",
    "/owner/metadata.js",
    "/owner/tasting.js",
];

#[tokio::test]
async fn collection_scripts_and_styles_are_local_and_conditional() {
    super::legacy_ui!(collection_scripts_and_styles_are_local_and_conditional);
    let server = Server::start().await;
    let cookie = server.login().await;

    let empty = server.send(COLLECTION, &cookie, "", 200).await;
    assert!(empty.contains("No bottles on this page."));
    assert_assets(&server, &empty, "empty", &[]).await;

    let (first, second) = drill_purchases::enter(&server, &cookie).await;
    let active = server.send(COLLECTION, &cookie, "", 200).await;
    assert_eq!(active.matches("Archive bottle</button>").count(), 2);
    assert_assets(
        &server,
        &active,
        "active",
        &[WITH_BOTTLES, WITH_ACTIVE_RELEASES, WITH_ACTIVE_BOTTLES],
    )
    .await;

    let csrf = csrf_value(&active);
    let headers = format!("{}{cookie}", server.origin());
    for bottle in [first, second] {
        let archive = json!({"csrf": csrf, "confirm": true, "bottle": bottle,
            "revision": "1", "action": "archive"});
        server
            .request(
                "POST /owner/archive",
                &headers,
                "application/json",
                archive.to_string(),
                303,
            )
            .await;
    }
    let filters = json!({"csrf": csrf, "search": "", "kind": "", "location": "", "tag": "",
        "status": "", "sort": "name", "archived": true});
    server.filters(&headers, &filters.to_string(), 303).await;
    let archived = server.send(COLLECTION, &cookie, "", 200).await;
    assert_eq!(archived.matches("Restore bottle</button>").count(), 2);
    // Archived purchases retain their photo viewer and release actions, but no purchase editors.
    assert_assets(
        &server,
        &archived,
        "archived-only",
        &[WITH_BOTTLES, WITH_ACTIVE_RELEASES],
    )
    .await;
}

async fn assert_assets(server: &Server, reply: &str, state: &str, additional: &[&[&str]]) {
    let mut expected = BASE.to_vec();
    for group in additional {
        expected.extend_from_slice(group);
    }
    expected.sort_unstable();
    assert_eq!(
        offline_assets::check(server, reply).await,
        expected,
        "{state} collection dependencies"
    );
}
