//! Partial #8 (F14, F16) / #7: compare the owner download with independent ZIP recovery.
use std::{fs, time::Duration};

use caskhead::{
    application::{
        BottleChange, CsvMode, bottle, bottle_metadata, bottle_photo, change_bottle, export_csv,
        set_bottle_photo,
    },
    domain::{BottleId, BottleMetadata, CollectionQuery, FieldValue},
    media::PhotoProcessor,
    storage,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

use super::{Server, csrf_value};

// Server::send reads UTF-8; the ZIP must be collected as bytes instead.
pub(super) async fn owner_zip(server: &Server, headers: &str, csrf: &str) -> Vec<u8> {
    let body = format!("csrf={csrf}&confirm=full");
    let request = format!(
        "POST /owner/backup.zip HTTP/1.1\r\nHost: {}\r\n{headers}Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        server.addr,
        body.len(),
    );
    let response = timeout(Duration::from_secs(5), async {
        let mut conn = TcpStream::connect(server.addr).await.unwrap();
        conn.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        conn.take(2 << 20).read_to_end(&mut response).await.unwrap();
        response
    })
    .await
    .unwrap();
    let split = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let (head, payload) = response.split_at(split + 4);
    let head = std::str::from_utf8(head).unwrap();
    assert!(head.starts_with("HTTP/1.1 200 "), "backup did not succeed");
    assert!(head.contains("\r\ncontent-type: application/zip\r\n"));
    assert!(head.contains(&format!("\r\ncontent-length: {}\r\n", payload.len())));
    payload.to_vec()
}

#[tokio::test]
async fn filtered_owner_csv_matches_scratch_reexport_from_owner_zip() {
    super::legacy_ui!(filtered_owner_csv_matches_scratch_reexport_from_owner_zip);
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'=Shared, synthetic rye');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,cost_minor,currency,location)
         VALUES(zeroblob(16),zeroblob(16),750,500,'opened',3400,'USD','Selected shelf'),
               (x'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',zeroblob(16),750,750,'sealed',5100,'USD','Other shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let other = BottleId([0xaa; 16]);
    // Put the data that CSV cannot carry on the purchase that CSV will omit.
    let metadata = BottleMetadata::new(
        vec!["gift".into()],
        vec![
            ("Count".into(), FieldValue::Integer(0)),
            ("Mark".into(), FieldValue::Text("001".into())),
            ("Signed".into(), FieldValue::Flag(false)),
        ],
    )
    .unwrap();
    let tagged = change_bottle(&pool, other, 1, BottleChange::Metadata(metadata.clone()))
        .await
        .unwrap();
    let mut png = Vec::new();
    let mut writer = png::Encoder::new(&mut png, 2, 1).write_header().unwrap();
    writer.write_image_data(&[7, 99]).unwrap();
    writer.finish().unwrap();
    let photo = PhotoProcessor::default().prepare(png).await.unwrap();
    let expected_png = photo.png().to_vec();
    let saved = set_bottle_photo(&pool, other, tagged.revision, photo)
        .await
        .unwrap();

    let source = dir.path().to_owned();
    let mut server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let headers = format!("{}{cookie}", server.origin());
    let shelf = "Selected shelf";
    let filters = serde_json::json!({"csrf":csrf,"search":"","kind":"","location":shelf,
        "tag":"","status":"","sort":"name","archived":false});
    server.filters(&headers, &filters.to_string(), 303).await;
    let selected = server.send("GET /owner/collection", &cookie, "", 200).await;
    let (_, version) = selected.split_once(r#"data-filter-version=""#).unwrap();
    let version = version.split_once('"').unwrap().0;
    let csv = server
        .send(
            "GET /owner/export.csv",
            &format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: {version}\r\n"),
            "",
            200,
        )
        .await;
    let before = csv.split_once("\r\n\r\n").unwrap().1.as_bytes();
    let mut reader = csv::Reader::from_reader(before);
    let mut rows = reader.records();
    let row = rows.next().unwrap().unwrap();
    assert_eq!(
        (&row[0], &row[3], &row[15], &row[17]),
        (
            "00000000-0000-0000-0000-000000000000",
            "'=Shared, synthetic rye",
            "3400",
            shelf
        )
    );
    assert!(rows.next().is_none(), "the second purchase is not selected");
    let zip = owner_zip(&server, &headers, csrf).await;

    let scratch = tempfile::tempdir().unwrap();
    let archive = scratch.path().join("backup.zip");
    fs::write(&archive, zip).unwrap();
    server.task.abort();
    assert!((&mut server.task).await.unwrap_err().is_cancelled());
    pool.close().await;
    drop(pool);
    drop(server);
    assert!(
        !source.try_exists().unwrap(),
        "restore must not use the source"
    );
    let stage = storage::restore_scratch(&archive, scratch.path())
        .await
        .unwrap();
    fs::remove_file(archive).unwrap();
    let restored = storage::open(stage.path()).await.unwrap();

    let query = CollectionQuery {
        location: Some(shelf.into()),
        ..Default::default()
    };
    let mut after = Vec::new();
    export_csv(&restored, &query, CsvMode::SpreadsheetSafe, &mut after)
        .await
        .unwrap();
    assert_eq!(
        after, before,
        "the scratch re-export must match the download byte for byte"
    );
    assert_eq!(bottle(&restored, other).await.unwrap(), saved);
    assert_eq!(
        bottle_metadata(&restored, other, saved.revision)
            .await
            .unwrap(),
        metadata
    );
    assert_eq!(
        bottle_photo(&restored, other, saved.revision)
            .await
            .unwrap(),
        Some(expected_png)
    );
    restored.close().await;
}
