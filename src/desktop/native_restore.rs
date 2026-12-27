//! Native full-backup regression: a session filter must not restrict recovery.
use super::*;
use crate::{
    application::{
        BottleChange, bottle, bottle_metadata, bottle_photo, change_bottle, set_bottle_photo,
    },
    domain::{BottleId, BottleMetadata, FieldValue},
    media::PhotoProcessor,
    storage,
};

#[tokio::test]
async fn native_filtered_backup_restores_hidden_purchase_and_fresh_authority() {
    legacy_ui!(native native_filtered_backup_restores_hidden_purchase_and_fresh_authority);
    const VISIBLE: &str = "00000000000000000000000000000000";
    const HIDDEN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let live = tempfile::tempdir().unwrap();
    let pool = storage::open(live.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Synthetic rye');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location)
         VALUES(zeroblob(16),zeroblob(16),750,500,'opened','Selected shelf'),
               (x'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',zeroblob(16),750,750,'sealed','Other shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let hidden = BottleId([0xaa; 16]);
    let metadata = BottleMetadata::new(
        vec!["gift".into()],
        vec![
            ("Count".into(), FieldValue::Integer(0)),
            ("Mark".into(), FieldValue::Text("001".into())),
            ("Signed".into(), FieldValue::Flag(false)),
        ],
    )
    .unwrap();
    let tagged = change_bottle(&pool, hidden, 1, BottleChange::Metadata(metadata.clone()))
        .await
        .unwrap();
    let mut input = Vec::new();
    let mut encoder = png::Encoder::new(&mut input, 2, 1);
    encoder
        .add_text_chunk("Comment".into(), "synthetic".into())
        .unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[7, 99]).unwrap();
    writer.finish().unwrap();
    let photo = PhotoProcessor::default().prepare(input).await.unwrap();
    let expected_png = photo.png().to_vec();
    let saved = set_bottle_photo(&pool, hidden, tagged.revision, photo)
        .await
        .unwrap();
    let visible = bottle(&pool, BottleId([0; 16])).await.unwrap();

    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let page = service
        .call(read(COLLECTION, Some(&old_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&page).unwrap();
    let old_csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned();
    let filters = serde_json::json!({"csrf": old_csrf, "search": "", "kind": "", "location": "Selected shelf", "tag": "", "status": "", "sort": "name", "archived": false});
    let post = |path: &str, cookie: &str, body: serde_json::Value| {
        Request::post(path)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    assert_eq!(
        service
            .call(post("/owner/filters", &old_cookie, filters))
            .await
            .unwrap()
            .status(),
        StatusCode::SEE_OTHER
    );
    let page = service
        .call(read(COLLECTION, Some(&old_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&page).unwrap();
    assert!(html.contains(&format!("Bottle ID: {VISIBLE}")));
    assert!(!html.contains(&format!("Bottle ID: {HIDDEN}")));

    let backup = service
        .call(submit(
            "/owner/backup.zip",
            ORIGIN,
            Some(&old_cookie),
            format!("csrf={old_csrf}&confirm=full"),
        ))
        .await
        .unwrap();
    assert_eq!(backup.status(), StatusCode::OK);
    assert_eq!(backup.headers()[header::CONTENT_TYPE], "application/zip");
    assert_eq!(
        backup.headers()[header::CONTENT_DISPOSITION],
        "attachment; filename=\"caskhead.zip\""
    );
    assert_eq!(backup.headers()[header::CACHE_CONTROL], "no-store");
    let zip = to_bytes(backup.into_body(), 2 * 1024 * 1024).await.unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let archive = scratch.path().join("backup.zip");
    std::fs::write(&archive, &zip).unwrap();
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);
    live.close().unwrap(); // Recovery cannot depend on source files.
    let copy = storage::restore_scratch(&archive, scratch.path())
        .await
        .unwrap();
    std::fs::remove_file(archive).unwrap();
    let restored = storage::open(copy.path()).await.unwrap();
    assert_eq!(bottle(&restored, BottleId([0; 16])).await.unwrap(), visible);
    assert_eq!(bottle(&restored, hidden).await.unwrap(), saved);
    assert_eq!(
        bottle_metadata(&restored, hidden, saved.revision)
            .await
            .unwrap(),
        metadata
    );
    assert_eq!(
        bottle_photo(&restored, hidden, saved.revision)
            .await
            .unwrap(),
        Some(expected_png.clone())
    );

    let fresh = DesktopAccess::new().unwrap();
    let new_cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &restored).unwrap());
    for cookie in [None, Some(old_cookie.as_str())] {
        assert_eq!(
            service
                .call(read(COLLECTION, cookie))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let page = service
        .call(read(COLLECTION, Some(&new_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let page = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&page).unwrap();
    for id in [VISIBLE, HIDDEN] {
        assert!(html.contains(&format!("Bottle ID: {id}")));
    }
    assert!(!html.contains(r#"id="applied-filters-label""#));
    let new_csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let photo_read = |csrf: &str| {
        Request::get("/owner/photo")
            .header(header::HOST, HOST)
            .header(header::COOKIE, &new_cookie)
            .header("x-caskhead-csrf", csrf)
            .header("x-caskhead-bottle", HIDDEN)
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(
        service.call(photo_read(&old_csrf)).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    let response = service.call(photo_read(new_csrf)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
    assert_eq!(
        response.headers()["x-caskhead-revision"],
        saved.revision.to_string().as_str()
    );
    let bytes = to_bytes(response.into_body(), crate::media::MAX_PHOTO_BYTES)
        .await
        .unwrap();
    assert_eq!(bytes.as_ref(), expected_png);
    drop(fresh);
    drop(service);
    restored.close().await;
}
