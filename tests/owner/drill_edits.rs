//! F03: validate and revision-check owner edits on a newly added purchase.
use super::{Server, assert_current_png, csrf_value};
use caskhead::media::PhotoProcessor;
use serde_json::{Value, json};

/// Edit the active revision-1 purchase and return the canonical PNG for the recovery check.
pub(super) async fn edit(server: &Server, cookie: &str, id: &str) -> Vec<u8> {
    const METADATA: &str = "POST /owner/metadata";
    const PHOTO: &str = "POST /owner/photo";
    const JSON: &str = "application/json";
    const PNG: &str = "image/png";
    let page = server.send("GET /owner", cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let origin = server.origin();
    let write = format!("{origin}{cookie}");
    let target = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {id}\r\n");
    let upload = |revision| format!("{origin}{target}X-Caskhead-Revision: {revision}\r\n");
    let metadata = |revision, fields: Value| {
        json!({"csrf": csrf, "confirm": true, "bottle": id, "revision": revision,
            "tags": ["gift"], "fields": fields})
    };

    server
        .request(
            METADATA,
            &write,
            JSON,
            metadata("1", json!([["Mark", "integer", "001"]])).to_string(),
            422,
        )
        .await;
    let png = tiny_png();
    server
        .request(PHOTO, &upload(1), PNG, &png[..24], 422)
        .await;
    let empty = server.send("GET /owner/photo", &target, "", 204).await;
    assert!(empty.contains("x-caskhead-revision: 1\r\n"));
    assert_eq!(
        current_metadata(server, &target, 1).await,
        json!({"tags": [], "fields": []})
    );

    let fields = json!([["Mark", "text", "001"]]);
    let saved = server
        .request(
            METADATA,
            &write,
            JSON,
            metadata("1", fields.clone()).to_string(),
            303,
        )
        .await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    let saved = server.request(PHOTO, &upload(2), PNG, &png, 303).await;
    assert!(saved.contains("location: /owner/collection\r\n"));

    // The photo advanced the same purchase revision. A stale clear must not
    // erase the metadata saved before the photo upload.
    let mut stale = metadata("2", json!([]));
    stale["tags"] = json!([]);
    server
        .request(METADATA, &write, JSON, stale.to_string(), 409)
        .await;
    assert_eq!(
        current_metadata(server, &target, 3).await,
        json!({"tags": ["gift"], "fields": fields})
    );

    let expected = PhotoProcessor::default().prepare(png).await.unwrap();
    assert_current_png(server, &target, csrf, 3, expected.png()).await;
    expected.png().to_vec()
}

pub(super) async fn current_metadata(server: &Server, target: &str, revision: i64) -> Value {
    let reply = server
        .send(
            "GET /owner/metadata",
            &format!("{target}X-Caskhead-Revision: {revision}\r\n"),
            "",
            200,
        )
        .await;
    serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap()
}

pub(super) fn tiny_png() -> Vec<u8> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 1, 1);
    // Distinguish the raw fixture from the canonical re-encoding.
    encoder
        .add_text_chunk("Comment".into(), "synthetic drill".into())
        .unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[42]).unwrap();
    writer.finish().unwrap();
    png
}
