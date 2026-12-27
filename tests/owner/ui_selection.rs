//! Exercise the compiled default and rollback as served over HTTP.
use super::Server;

const SCRIPT: &str = "GET /owner/ui/assets/owner.js";
const STYLE: &str = "GET /owner/ui/assets/owner.css";

#[tokio::test]
async fn browser_defaults_to_the_compiled_ui() {
    if super::ui_subprocess(module_path!(), "browser_defaults_to_the_compiled_ui", None) {
        return;
    }
    collection(cfg!(feature = "owner-ui")).await;
}

#[tokio::test]
async fn explicit_legacy_keeps_the_original_collection() {
    if super::ui_subprocess(
        module_path!(),
        "explicit_legacy_keeps_the_original_collection",
        Some("legacy"),
    ) {
        return;
    }
    collection(false).await;
}

#[cfg(not(feature = "owner-ui"))]
#[tokio::test]
async fn candidate_alias_cannot_enable_uncompiled_routes() {
    if super::ui_subprocess(
        module_path!(),
        "candidate_alias_cannot_enable_uncompiled_routes",
        Some("candidate"),
    ) {
        return;
    }
    collection(false).await;
}

async fn collection(redesign: bool) {
    let server = Server::start().await;
    server.send("GET /owner/collection", "", "", 401).await;
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(page.contains("/owner/ui/assets/owner.js"), redesign);
    assert_eq!(page.contains("Results · Page 1"), !redesign);
    if redesign {
        for (asset, mime) in [(SCRIPT, "text/javascript"), (STYLE, "text/css")] {
            server.send(asset, "", "", 401).await;
            let response = server.send(asset, &cookie, "", 200).await;
            assert!(response.contains(&format!("content-type: {mime}")));
        }
    } else {
        for path in [
            SCRIPT,
            STYLE,
            "GET /owner/ui/overview",
            "GET /owner/ui/tools",
            "GET /owner/ui/transfers",
            "GET /owner/ui/assets/appearance.js",
            "GET /owner/ui/collection/1",
            "GET /owner/ui/drafts",
            "GET /owner/ui/bottle",
            "GET /owner/ui/legacy/1",
        ] {
            server.send(path, "", "", 404).await;
            server.send(path, &cookie, "", 404).await;
        }
    }
}
