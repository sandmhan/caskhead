//! F14: an explicitly raw, filtered download can be imported without data loss.
use super::{Server, csrf_value};

fn body(response: &str) -> &str {
    response.split_once("\r\n\r\n").unwrap().1
}

fn records(csv: &str) -> Vec<Vec<String>> {
    let mut reader = csv::Reader::from_reader(csv.as_bytes());
    assert_eq!(reader.headers().unwrap().len(), 20);
    reader
        .records()
        .map(|row| row.unwrap().iter().map(str::to_owned).collect())
        .collect()
}

#[tokio::test]
async fn filtered_raw_download_preview_commit_and_reexport_roundtrip() {
    super::legacy_ui!(filtered_raw_download_preview_commit_and_reexport_roundtrip);
    let source = Server::start().await;
    let destination = Server::start().await;
    let pool = caskhead::storage::open(source.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,brand,name,type,age_years,abv_bp,batch,notes)
         VALUES(X'00112233445546778899aabbccddeeff','+Brand','=Selected',
                'Rye',12,4750,'Batch 1','@first line' || char(10) || 'second, ' || char(34) || 'quoted' || char(34) || ' line'),
               (X'11112233445546778899aabbccddeeff','Other','Unselected',
                'Malt',NULL,NULL,NULL,NULL);
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location)
         VALUES(X'10112233445546778899aabbccddeeff',X'00112233445546778899aabbccddeeff',
                750,500,'opened','2024-01-02',12345,'USD','Shelf'),
               (X'20112233445546778899aabbccddeeff',X'11112233445546778899aabbccddeeff',
                750,750,'sealed',NULL,NULL,NULL,'Elsewhere');
         INSERT INTO bottle_metadata(bottle_id,revision)
         VALUES(X'10112233445546778899aabbccddeeff',1);
         INSERT INTO bottle_tag(bottle_id,revision,tag)
         VALUES(X'10112233445546778899aabbccddeeff',1,'peat');",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let source_cookie = source.login().await;
    let page = source
        .send("GET /owner/collection", &source_cookie, "", 200)
        .await;
    let source_csrf = csrf_value(&page);
    let filters = serde_json::json!({"csrf": source_csrf, "search": "", "kind": "", "location": "Shelf", "tag": "", "status": "", "sort": "name", "archived": false});
    source
        .filters(
            &format!("{}{source_cookie}", source.origin()),
            &filters.to_string(),
            303,
        )
        .await;
    let auth =
        format!("{source_cookie}X-Caskhead-Csrf: {source_csrf}\r\nX-Caskhead-Filters: 1\r\n");
    let raw_reply = source
        .send(
            "GET /owner/export.csv",
            &format!("{auth}X-Caskhead-Csv: raw-confirmed\r\n"),
            "",
            200,
        )
        .await;
    let safe_reply = source.send("GET /owner/export.csv", &auth, "", 200).await;
    let raw = body(&raw_reply);
    let rows = records(raw);
    assert_eq!(rows.len(), 1, "only the selected bottle is exported");
    assert_eq!(
        rows[0],
        [
            "10112233-4455-4677-8899-aabbccddeeff",
            "00112233-4455-4677-8899-aabbccddeeff",
            "+Brand",
            "=Selected",
            "Rye",
            "",
            "",
            "",
            "12",
            "47.50",
            "Batch 1",
            "750",
            "500",
            "opened",
            "2024-01-02",
            "12345",
            "USD",
            "Shelf",
            "[\"peat\"]",
            "@first line\nsecond, \"quoted\" line",
        ]
    );
    let mut protected = rows.clone();
    for column in [2, 3, 19] {
        protected[0][column].insert(0, '\'');
    }
    assert_eq!(records(body(&safe_reply)), protected);

    let dest_cookie = destination.login().await;
    let page = destination
        .send("GET /owner/collection", &dest_cookie, "", 200)
        .await;
    let dest_csrf = csrf_value(&page);
    let headers = format!(
        "{}{dest_cookie}X-Caskhead-Csrf: {dest_csrf}\r\n",
        destination.origin()
    );
    let preview = destination
        .request("POST /owner/import/preview", &headers, "text/csv", raw, 200)
        .await;
    let preview: serde_json::Value = serde_json::from_str(body(&preview)).unwrap();
    assert_eq!(preview["data_records"], 1);
    assert_eq!(preview["issues"], serde_json::json!([]));
    let token = preview["token"].as_str().unwrap();
    assert_eq!(token.len(), 64);
    assert!(
        token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    let confirm = format!(
        "{headers}X-Caskhead-Preview: {token}\r\nX-Caskhead-Duplicates: reject\r\nX-Caskhead-Confirm: import\r\n"
    );
    let committed = destination
        .request("POST /owner/import/commit", &confirm, "text/csv", raw, 200)
        .await;
    let result: serde_json::Value = serde_json::from_str(body(&committed)).unwrap();
    assert_eq!(result, serde_json::json!({"inserted": 1, "skipped": 0}));
    let reexport = destination
        .send(
            "GET /owner/export.csv",
            &format!("{dest_cookie}X-Caskhead-Csrf: {dest_csrf}\r\nX-Caskhead-Filters: 0\r\nX-Caskhead-Csv: raw-confirmed\r\n"),
            "",
            200,
        )
        .await;
    assert_eq!(
        records(body(&reexport)),
        rows,
        "all exported IDs and fields survive import"
    );
}
