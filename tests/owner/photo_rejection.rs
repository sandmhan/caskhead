//! F03 (#7): rejected replacements leave the saved photo and revision unchanged.
use super::{Server, assert_current_png, csrf_value};
use caskhead::{
    application::{bottle, bottle_photo},
    domain::BottleId,
    media::{MAX_PHOTO_BYTES, PhotoProcessor},
    storage,
};

#[tokio::test]
async fn rejected_photo_replacements_preserve_saved_photo_and_revision() {
    super::legacy_ui!(rejected_photo_replacements_preserve_saved_photo_and_revision);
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

    let malformed = &replacement[..replacement.len() - 1]; // Truncated IEND.
    let oversized = over_pixel_limit_png();
    // Exercise the raster limit, not the HTTP body size limit.
    assert!(oversized.len() < MAX_PHOTO_BYTES);
    let headers = upload(2);
    for (body, status) in [(malformed, 422), (oversized.as_slice(), 413)] {
        server.request(POST, &headers, PNG, body, status).await;
        assert_eq!(bottle(&pool, ID).await.unwrap().revision, 2);
        assert_current_png(&server, &target, csrf, 2, old.png()).await;
    }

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

fn over_pixel_limit_png() -> Vec<u8> {
    // One row over 20 million pixels. A packed 1-bit raster keeps the
    // complete image cheap to generate without relying on a truncated header.
    const WIDTH: u32 = 5_000;
    const HEIGHT: u32 = 4_001;
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, WIDTH, HEIGHT);
    encoder.set_depth(png::BitDepth::One);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&vec![0; (WIDTH / 8 * HEIGHT) as usize])
        .unwrap();
    writer.finish().unwrap();
    bytes
}
