//! F14 (#8, #15): native CSV downloads report logical data records, not physical lines.
use super::{Server, csrf_value, csv_body, csv_filter_version, rendered_filter};

const RELEASE_NAME: &str = "=Sample";
const NOTES: &str = "@first line\r\nsecond, \"quoted\" line";

fn assert_record_count(reply: &str, data_records: usize) {
    let (head, _) = reply.split_once("\r\n\r\n").unwrap();
    let values: Vec<_> = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.eq_ignore_ascii_case("X-Caskhead-Csv-Records"))
        .map(|(_, value)| value.trim_matches([' ', '\t']))
        .collect();
    let expected = data_records.to_string();
    assert_eq!(values, [expected.as_str()], "X-Caskhead-Csv-Records");
}

#[tokio::test]
async fn csv_download_counts_data_records_in_both_modes() {
    super::legacy_ui!(csv_download_counts_data_records_in_both_modes);
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::query("INSERT INTO release(id,name,notes) VALUES(zeroblob(16),?,?)")
        .bind(RELEASE_NAME)
        .bind(NOTES)
        .execute(&pool)
        .await
        .unwrap();
    // One more match than fits on one page, plus a wrong-location bottle and an archived match.
    sqlx::raw_sql(
        "WITH RECURSIVE nums(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM nums WHERE n<28)
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location,archive_at)
         SELECT unhex(printf('%032x',n)),zeroblob(16),750,500-n,'opened',
                CASE WHEN n=28 THEN 'South' ELSE 'North' END,
                CASE WHEN n=27 THEN CURRENT_TIMESTAMP END FROM nums;",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let filter_headers = format!("{}{cookie}", server.origin());
    for (location, route, count, page_count) in [
        ("North", "GET /owner/collection/2", 26, 1),
        ("Missing", "GET /owner/collection", 0, 0),
    ] {
        let filters = serde_json::json!({
            "csrf": csrf, "search": "", "kind": "", "location": location,
            "tag": "", "status": "", "sort": "remaining", "archived": false,
        });
        server
            .filters(&filter_headers, &filters.to_string(), 303)
            .await;
        let page = server.send(route, &cookie, "", 200).await;
        assert_eq!(rendered_filter(&page, "location"), location);
        assert_eq!(
            page.matches(r#"<p class="bottle-id">Bottle ID: "#).count(),
            page_count
        );
        let version = csv_filter_version(&page);
        for (mode, filename, prefix) in [
            ("", "caskhead.csv", "'"),
            ("X-Caskhead-Csv: raw-confirmed\r\n", "caskhead-raw.csv", ""),
        ] {
            let auth = format!(
                "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: {version}\r\n{mode}"
            );
            let reply = server.send("GET /owner/export.csv", &auth, "", 200).await;
            let mut reader = csv::Reader::from_reader(csv_body(&reply, filename).as_bytes());
            let columns = reader.headers().unwrap();
            assert_eq!(columns.len(), 20);
            assert_eq!((&columns[0], &columns[19]), ("bottle_id", "notes"));
            let rows: Vec<_> = reader.records().collect::<Result<_, _>>().unwrap();
            assert_record_count(&reply, rows.len());
            assert_eq!(rows.len(), count, "{location}: {filename}");

            let name = format!("{prefix}{RELEASE_NAME}");
            let notes = format!("{prefix}{NOTES}");
            // Least remaining first, across both pages; archived and South IDs are excluded.
            for (n, row) in (1..=count).rev().zip(rows) {
                assert_eq!(&row[0], format!("00000000-0000-0000-0000-{n:012x}"));
                assert_eq!(&row[1], "00000000-0000-0000-0000-000000000000");
                assert_eq!(&row[3], name.as_str());
                assert_eq!(&row[17], location);
                assert_eq!(&row[19], notes.as_str());
            }
        }
    }
}

#[tokio::test]
async fn csv_download_keeps_all_records_above_the_import_limit() {
    super::legacy_ui!(csv_download_keeps_all_records_above_the_import_limit);
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES(zeroblob(16),'Sample');
         WITH RECURSIVE nums(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM nums WHERE n<10001)
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
         SELECT unhex(printf('%032x',n)),zeroblob(16),750,750,'sealed' FROM nums;",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let version = csv_filter_version(&page);
    let auth = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: {version}\r\nX-Caskhead-Csv: raw-confirmed\r\n"
    );
    let reply = server.send("GET /owner/export.csv", &auth, "", 200).await;
    let mut reader = csv::Reader::from_reader(csv_body(&reply, "caskhead-raw.csv").as_bytes());
    let mut rows = reader.records();
    for n in 1..=10_001 {
        let row = rows.next().unwrap().unwrap();
        assert_eq!(&row[0], format!("00000000-0000-0000-0000-{n:012x}"));
    }
    assert!(rows.next().is_none());
    assert_record_count(&reply, 10_001);
}
