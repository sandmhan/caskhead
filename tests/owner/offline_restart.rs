//! HTTP companion to the N01 desktop drill. Network denial and browser observation are separate.
use super::{
    Server, assert_current_png, csrf_value, drill_edits, inventory_drill, offline_purchases,
    offline_skip, offline_views, rendered_filter,
};
use caskhead::{media::PhotoProcessor, storage};
use serde_json::json;

const COLLECTION: &str = "GET /owner/collection";

#[tokio::test]
async fn filtered_download_skip_and_photo_survive_restart_without_the_session() {
    super::legacy_ui!(filtered_download_skip_and_photo_survive_restart_without_the_session);
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let (north, south) = offline_purchases::enter(&server, &cookie).await;
    let page = server.send(COLLECTION, &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    select_north(&server, &cookie, csrf, &north).await;

    let target = photo_headers(&cookie, csrf, &north);
    let upload = format!("{}{target}X-Caskhead-Revision: 1\r\n", server.origin());
    let png = drill_edits::tiny_png();
    let saved = server
        .request("POST /owner/photo", &upload, "image/png", &png, 303)
        .await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    let photo = PhotoProcessor::default().prepare(png).await.unwrap();
    assert_current_png(&server, &target, csrf, 2, photo.png()).await;
    offline_skip::check(&server, &cookie, &north).await;
    offline_views::check(&server, &cookie).await;

    // Close both the listener and the store without clearing filters or signing out.
    let dir = inventory_drill::stop(server, pool).await;
    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    server.send(COLLECTION, &cookie, "", 401).await;
    server.send("GET /owner/photo", &target, "", 401).await;
    let cookie = server.login().await;
    let page = server.send(COLLECTION, &cookie, "", 200).await;
    assert_eq!(rendered_filter(&page, "location"), "");
    assert_eq!(page.matches("data-bottle=\"").count(), 2);
    for (id, revision) in [(&north, 2), (&south, 1)] {
        assert!(page.contains(&format!(r#"data-bottle="{id}" data-revision="{revision}""#)));
    }
    let csrf = csrf_value(&page);
    let target = photo_headers(&cookie, csrf, &north);
    assert_current_png(&server, &target, csrf, 2, photo.png()).await;
    let sibling = photo_headers(&cookie, csrf, &south);
    server.send("GET /owner/photo", &sibling, "", 204).await;
    select_north(&server, &cookie, csrf, &north).await;
    offline_views::check(&server, &cookie).await;
    inventory_drill::stop(server, pool).await.close().unwrap();
}

fn photo_headers(cookie: &str, csrf: &str, id: &str) -> String {
    format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {id}\r\n")
}

async fn select_north(server: &Server, cookie: &str, csrf: &str, north: &str) {
    let filters = json!({"csrf": csrf, "location": "Shelf North", "search": "", "kind": "",
        "tag": "", "status": "", "sort": "name", "archived": false});
    server
        .filters(
            &format!("{}{cookie}", server.origin()),
            &filters.to_string(),
            303,
        )
        .await;
    let page = server.send(COLLECTION, cookie, "", 200).await;
    assert_eq!(rendered_filter(&page, "location"), "Shelf North");
    assert_eq!(page.matches("data-bottle=\"").count(), 1);
    assert!(page.contains(&format!(r#"data-bottle="{north}""#)));
}
