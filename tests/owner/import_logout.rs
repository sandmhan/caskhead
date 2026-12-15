//! Owner CSV import revocation while SQLite's writer is busy (F14, N03, #15).
use super::{Server, csrf_value};
use sqlx::sqlite::SqlitePoolOptions;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{sync::Notify, time::timeout};

const PREVIEW: &str = "POST /owner/import/preview";
const CSV: &str = concat!(
    "bottle_id,release_id,brand,name,type,distillery,country,region,age_years,abv_percent,batch,",
    "capacity_ml,remaining_ml,status,purchase_date,cost_minor,currency,location,tags,notes\n",
    "00000000-0000-0000-0000-000000000001,00000000-0000-0000-0000-000000000002,",
    "Synthetic brand,Synthetic release,,Synthetic distillery,,,,,,750,750,sealed,,,,,",
    "\"[\"\"test\"\"]\",\n",
);

#[tokio::test]
async fn import_logout_while_waiting_for_sqlite_writer_does_not_persist() {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let checkout = Arc::new(Notify::new());
    let watch_checkout = Arc::new(AtomicBool::new(false));
    let (signal, armed) = (checkout.clone(), watch_checkout.clone());
    // Use a separate, single-connection pool for HTTP so the held writer below
    // causes SQLite contention, not pool exhaustion. Only observe the commit.
    let owner_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .test_before_acquire(false)
        .before_acquire(move |_, _| {
            if armed.load(Ordering::Relaxed) {
                signal.notify_one();
            }
            Box::pin(async { Ok(true) })
        })
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    let server = Server::with_pool(dir, owner_pool.clone()).await;
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&account);
    let headers = format!("{}{cookie}", server.origin());
    let upload = format!("{headers}X-Caskhead-Csrf: {csrf}\r\n");
    let preview = server.request(PREVIEW, &upload, "text/csv", CSV, 200).await;
    let report: serde_json::Value =
        serde_json::from_str(preview.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(report["data_records"], 1);
    assert_eq!(report["issues"], serde_json::json!([]));
    let token = report["token"].as_str().expect("valid preview grant");
    let commit = format!(
        "{upload}X-Caskhead-Preview: {token}\r\nX-Caskhead-Duplicates: reject\r\nX-Caskhead-Confirm: import\r\n"
    );

    let writer = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    watch_checkout.store(true, Ordering::Relaxed);
    tokio::join!(
        server.request("POST /owner/import/commit", &commit, "text/csv", CSV, 401),
        async {
            // A busy transfer alone could still be parsing the upload. Wait
            // until confirmation reaches the database, after the grant check.
            timeout(Duration::from_secs(5), checkout.notified())
                .await
                .expect("confirmed import did not reach SQLite");
            server.request(PREVIEW, &upload, "text/csv", CSV, 429).await;
            server
                .send("POST /owner/logout", &headers, &format!("csrf={csrf}"), 303)
                .await;
            writer.rollback().await.unwrap();
        }
    );

    // A 401 after committing would still leave purchases or related data.
    let counts: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM distillery), (SELECT count(*) FROM release),
                (SELECT count(*) FROM bottle), (SELECT count(*) FROM bottle_history),
                (SELECT count(*) FROM bottle_metadata), (SELECT count(*) FROM bottle_tag)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        counts,
        (0, 0, 0, 0, 0, 0),
        "logout must prevent persistence"
    );
    owner_pool.close().await;
    pool.close().await;
}
