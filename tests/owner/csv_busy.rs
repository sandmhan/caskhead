//! F14 (#8, #15): busy CSV transfers do not mutate the collection.
use super::{Server, csrf_value, csv_body, csv_filter_version, upload_response, wait_for_continue};
use serde_json::{Value, json};
use tokio::{io::AsyncWriteExt, net::TcpStream};

const PREVIEW: &str = "POST /owner/import/preview";
const COMMIT: &str = "POST /owner/import/commit";
const CSV: &str = concat!(
    "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,",
    "capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes\n",
    "00000000-0000-0000-0000-000000000001,00000000-0000-0000-0000-000000000002,",
    "Synthetic brand,=Synthetic release,,Synthetic distillery,,,,,,750,750,sealed,,,,,",
    "\"[]\",\n",
);

fn report(response: &str) -> Value {
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

async fn begin_upload(server: &Server, route: &str, headers: &str) -> TcpStream {
    let mut connection = TcpStream::connect(server.addr).await.unwrap();
    let request = format!(
        "{route} HTTP/1.1\r\nHost: {}\r\n{headers}Content-Type: text/csv\r\nContent-Length: {}\r\nExpect: 100-continue\r\nConnection: close\r\n\r\n",
        server.addr,
        CSV.len()
    );
    connection.write_all(request.as_bytes()).await.unwrap();
    connection
}

#[tokio::test]
async fn csv_busy_rejects_transfers_without_mutation_then_allows_explicit_retry() {
    super::legacy_ui!(csv_busy_rejects_transfers_without_mutation_then_allows_explicit_retry);
    let server = Server::start().await;
    let pool = caskhead::storage::open_current_read_only(server.dir.path())
        .await
        .unwrap();
    let mut observer = pool.acquire().await.unwrap();
    let cookie = server.login().await;
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let upload = format!("{}{cookie}X-Caskhead-Csrf: {csrf}\r\n", server.origin());
    let export = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: {}\r\n",
        csv_filter_version(&page)
    );

    // Obtain an actual grant for these exact bytes before occupying the slot.
    let initial = report(&server.request(PREVIEW, &upload, "text/csv", CSV, 200).await);
    assert_eq!(initial["data_records"], 1);
    assert_eq!(initial["issues"], json!([]));
    let token = initial["token"].as_str().unwrap();
    let confirmed = format!(
        "{upload}X-Caskhead-Preview: {token}\r\nX-Caskhead-Duplicates: reject\r\nX-Caskhead-Confirm: import\r\n"
    );
    let before: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();

    let mut held = begin_upload(&server, PREVIEW, &upload).await;
    wait_for_continue(&mut held).await;
    let split = CSV.len() / 2;
    held.write_all(&CSV.as_bytes()[..split]).await.unwrap();

    for mode in ["", "X-Caskhead-Csv: raw-confirmed\r\n"] {
        server
            .send("GET /owner/export.csv", &format!("{export}{mode}"), "", 429)
            .await;
    }
    // The first reply must be final 429, not 100 Continue: the rejected
    // preview and confirmation never get to send any CSV bytes.
    for (route, headers) in [(PREVIEW, upload.as_str()), (COMMIT, confirmed.as_str())] {
        upload_response(begin_upload(&server, route, headers).await, 429).await;
    }
    let after: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    assert_eq!(after, before, "busy requests must not write the collection");
    let counts: (i64, i64) =
        sqlx::query_as("SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM bottle)")
            .fetch_one(&mut *observer)
            .await
            .unwrap();
    assert_eq!(counts, (0, 0));

    // Complete the admitted preview and await its final response, rather than
    // racing a dropped connection or sleeping for the slot to become free.
    held.write_all(&CSV.as_bytes()[split..]).await.unwrap();
    upload_response(held, 200).await;
    let fresh = report(&server.request(PREVIEW, &upload, "text/csv", CSV, 200).await);
    assert_eq!(fresh["data_records"], 1);
    assert_eq!(fresh["issues"], json!([]));
    let confirmed = format!(
        "{upload}X-Caskhead-Preview: {}\r\nX-Caskhead-Duplicates: reject\r\nX-Caskhead-Confirm: import\r\n",
        fresh["token"].as_str().unwrap()
    );
    let saved = server
        .request(COMMIT, &confirmed, "text/csv", CSV, 200)
        .await;
    assert_eq!(report(&saved), json!({"inserted": 1, "skipped": 0}));
    for (mode, filename, expected) in [
        ("", "caskhead.csv", "'=Synthetic release"),
        (
            "X-Caskhead-Csv: raw-confirmed\r\n",
            "caskhead-raw.csv",
            "=Synthetic release",
        ),
    ] {
        let response = server
            .send("GET /owner/export.csv", &format!("{export}{mode}"), "", 200)
            .await;
        let mut reader = csv::Reader::from_reader(csv_body(&response, filename).as_bytes());
        let rows: Vec<_> = reader.records().collect::<Result<_, _>>().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(&rows[0][0], "00000000-0000-0000-0000-000000000001");
        assert_eq!(&rows[0][3], expected);
    }
}
