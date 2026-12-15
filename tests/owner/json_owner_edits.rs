//! F03 (#7), F15 (#15): create two metadata revisions through the owner API for JSON transfer.
use super::{Server, csrf_value};
use serde_json::{Value, json};

/// Replace metadata on the first purchase from `drill_purchases::enter`, leaving it at revision 3.
pub(super) async fn apply(server: &Server, cookie: &str, first: &str) {
    let page = server.send("GET /owner/collection", cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let write = format!("{}{cookie}", server.origin());
    let target = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {first}\r\n");
    let save = |revision, tags: Value, fields: &Value, status| {
        let body = json!({"csrf": csrf, "confirm": true, "bottle": first,
            "revision": revision, "tags": tags, "fields": fields});
        server.request(
            "POST /owner/metadata",
            &write,
            "application/json",
            body.to_string(),
            status,
        )
    };

    let original = json!([["Batch", "text", "001"]]);
    let saved = save("1", json!(["Old"]), &original, 303).await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    assert_eq!(
        current(server, &target, 2).await,
        json!({"tags": ["old"], "fields": original})
    );

    let replacement = json!([
        ["Batch", "text", "雪\r\n001"],
        ["Offset", "integer", "-9223372036854775808"],
        ["Signed", "flag", "false"]
    ]);
    let saved = save("2", json!([" Gift ", "GIFT", "Oak"]), &replacement, 303).await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    let expected = json!({"tags": ["gift", "oak"], "fields": replacement});
    assert_eq!(current(server, &target, 3).await, expected);

    // A clear reviewed one revision ago must not add a marker or erase any field.
    save("2", json!([]), &json!([]), 409).await;
    assert_eq!(current(server, &target, 3).await, expected);
}

async fn current(server: &Server, target: &str, revision: u32) -> Value {
    let reply = server
        .send(
            "GET /owner/metadata",
            &format!("{target}X-Caskhead-Revision: {revision}\r\n"),
            "",
            200,
        )
        .await;
    let (headers, body) = reply.split_once("\r\n\r\n").unwrap();
    assert!(
        headers
            .lines()
            .any(|line| line == "content-type: application/json")
    );
    serde_json::from_str(body).unwrap()
}
