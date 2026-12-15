//! F16, F03 (#8): edit a recovered purchase and verify it after reopening.
use super::{Server, assert_current_png, csrf_value, drill_edits::current_metadata};
use serde_json::{Value, json};

/// On the recovered drill fixture, change only the second purchase's tag.
pub(super) async fn edit(server: &Server, cookie: &str, first: &str, second: &str, png: &[u8]) {
    let page = server.send("GET /owner", cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let loaded = assert_state(server, cookie, csrf, [first, second], png, 3, "gift").await;

    // The owner API replaces both arrays, so pass back the loaded fields unchanged.
    let body = json!({"csrf": csrf, "confirm": true, "bottle": second,
        "revision": "3", "tags": ["recovered"], "fields": loaded["fields"]});
    let saved = server
        .request(
            "POST /owner/metadata",
            &format!("{}{cookie}", server.origin()),
            "application/json",
            body.to_string(),
            303,
        )
        .await;
    assert!(saved.contains("location: /owner/collection\r\n"));
}

/// With a fresh owner session after restart, verify the edit without writing.
pub(super) async fn check(server: &Server, cookie: &str, first: &str, second: &str, png: &[u8]) {
    let page = server.send("GET /owner", cookie, "", 200).await;
    let csrf = csrf_value(&page);
    assert_state(server, cookie, csrf, [first, second], png, 4, "recovered").await;
}

async fn assert_state(
    server: &Server,
    cookie: &str,
    csrf: &str,
    [first, second]: [&str; 2],
    png: &[u8],
    revision: i64,
    tag: &str,
) -> Value {
    assert_ne!(first, second);
    let target = |id| format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {id}\r\n");
    let edited = target(second);
    assert_current_png(server, &edited, csrf, revision, png).await;
    let loaded = current_metadata(server, &edited, revision).await;
    assert_eq!(
        loaded,
        json!({"tags": [tag], "fields": [["Mark", "text", "001"]]})
    );

    let sibling = target(first);
    let empty = server.send("GET /owner/photo", &sibling, "", 204).await;
    assert!(empty.contains("x-caskhead-revision: 1\r\n"));
    assert_eq!(
        current_metadata(server, &sibling, 1).await,
        json!({"tags": [], "fields": []})
    );
    loaded
}
