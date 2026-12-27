//! F03 (#7): a busy replacement leaves the saved photo and revision unchanged.
use super::{
    Server, assert_current_png, begin_upload, csrf_value, upload_response, wait_for_continue,
};
use caskhead::{
    application::{bottle, bottle_photo},
    domain::BottleId,
    media::PhotoProcessor,
    storage,
};
use tokio::io::AsyncWriteExt;

#[tokio::test]
async fn photo_upload_busy_preserves_saved_photo_until_explicit_retry() {
    super::legacy_ui!(photo_upload_busy_preserves_saved_photo_until_explicit_retry);
    const POST: &str = "POST /owner/photo";
    const PNG: &str = "image/png";
    const ID: BottleId = BottleId([0; 16]);
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
        INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
        VALUES(zeroblob(16),zeroblob(16),700,700,'sealed');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let origin = server.origin();
    let target = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {:032x}\r\n",
        0
    );
    let upload = |revision| format!("{origin}{target}X-Caskhead-Revision: {revision}\r\n");

    let original = tiny_png(42);
    let replacement = tiny_png(99);
    let processor = PhotoProcessor::default();
    let old = processor.prepare(original.clone()).await.unwrap();
    let new = processor.prepare(replacement.clone()).await.unwrap();
    assert_ne!(old.png(), new.png());
    server.request(POST, &upload(1), PNG, &original, 303).await;
    assert_current_png(&server, &target, csrf, 2, old.png()).await;

    let headers = upload(2);
    let invalid = b"not a PNG";
    let framing = format!("Content-Length: {}", invalid.len());
    let mut competitor = begin_upload(&server, &headers, &framing).await;
    // Hold the admitted transfer at the body boundary instead of racing it.
    wait_for_continue(&mut competitor).await;
    server.request(POST, &headers, PNG, &replacement, 429).await;
    let revision = bottle(&pool, ID).await.unwrap().revision;
    assert_eq!(revision, 2);
    assert_eq!(
        bottle_photo(&pool, ID, revision).await.unwrap().as_deref(),
        Some(old.png())
    );

    // Finish with an invalid image and wait for its final response, so the
    // competitor releases the slot without updating the bottle.
    competitor.write_all(invalid).await.unwrap();
    upload_response(competitor, 422).await;
    assert_current_png(&server, &target, csrf, 2, old.png()).await;

    let saved = server.request(POST, &headers, PNG, &replacement, 303).await;
    assert!(saved.contains("location: /owner/collection\r\n"));
    assert_current_png(&server, &target, csrf, 3, new.png()).await;
    assert_eq!(
        bottle_photo(&pool, ID, 2).await.unwrap().as_deref(),
        Some(old.png())
    );
    pool.close().await;
}

fn tiny_png(pixel: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut writer = png::Encoder::new(&mut bytes, 1, 1).write_header().unwrap();
    writer.write_image_data(&[pixel]).unwrap();
    writer.finish().unwrap();
    bytes
}
