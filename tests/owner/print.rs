//! Loopback print regressions use only synthetic collection data.
use super::{Server, csrf_value, paused_collection};
use std::time::Duration;
use tokio::time::timeout;

fn filter_version(page: &str) -> &str {
    page.split_once("data-filter-version=\"")
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
}

#[tokio::test]
async fn print_is_private_unpaged_filtered_and_escaped() {
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,brand,type,abv_bp,notes) VALUES
         (x'11111111111111111111111111111111','Rye <script>alert(1)</script>','A & B','Malt <Reserve>',4725,'secret-release-note'),
         (x'22222222222222222222222222222222','Zebra last match','Other brand','Malt',4000,'other-private-note'),
         (x'33333333333333333333333333333333','Excluded release','Excluded brand','Malt',4200,'excluded-private-note');
         WITH RECURSIVE nums(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM nums WHERE n<27)
         INSERT INTO bottle(id,release_id,purchase_date,cost_minor,currency,capacity_ml,remaining_ml,status,location)
         SELECT CAST(printf('%016d',n) AS BLOB), x'11111111111111111111111111111111',
                '2001-02-03',987654,'USD',700,700,'sealed','secret-filter-location' FROM nums;
         INSERT INTO bottle(id,release_id,purchase_date,cost_minor,currency,capacity_ml,remaining_ml,status,location) VALUES
         (x'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa',x'22222222222222222222222222222222','2001-02-03',987654,'USD',700,700,'sealed','secret-filter-location'),
         (x'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb',x'33333333333333333333333333333333','2001-02-03',987654,'USD',700,700,'sealed','elsewhere');
         INSERT INTO bottle_metadata SELECT id,revision FROM bottle;
         INSERT INTO bottle_tag SELECT bottle_id,revision,'secret-filter-tag' FROM bottle_metadata;",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let denied = server.send("GET /owner/print/0", "", "", 401).await;
    assert!(!denied.contains("Zebra last match"));
    let cookie = server.login().await;
    let collection = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(filter_version(&collection), "0");
    let csrf = csrf_value(&collection);
    let initial = server.send("GET /owner/print/0", &cookie, "", 200).await;
    assert!(initial.contains("Excluded release"));
    let headers = format!("{}{cookie}", server.origin());
    let filters = serde_json::json!({"csrf":csrf,"search":"","kind":"","location":"secret-filter-location",
        "tag":"secret-filter-tag","status":"","sort":"name","archived":false});
    server.filters(&headers, &filters.to_string(), 303).await;
    let collection = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(collection.contains("Next page"));
    assert!(!collection.contains("Zebra last match"));
    let version = filter_version(&collection);
    assert_ne!(version, "0");
    let stale = server.send("GET /owner/print/0", &cookie, "", 409).await;
    assert!(!stale.contains("Zebra last match"));
    let query = server
        .send(
            &format!("GET /owner/print/{version}?secret-query"),
            &cookie,
            "",
            400,
        )
        .await;
    assert!(!query.contains("secret-query") && !query.contains("Zebra last match"));
    let response = server
        .send(&format!("GET /owner/print/{version}"), &cookie, "", 200)
        .await;
    let html = response.split_once("\r\n\r\n").unwrap().1;
    assert!(html.contains("href=\"/owner/print.css\""));
    assert_eq!(
        html.matches("Rye &lt;script&gt;alert(1)&lt;/script&gt;")
            .count(),
        27
    );
    for visible in [
        "A &amp; B",
        "Malt &lt;Reserve&gt;",
        "47.25",
        "Zebra last match",
        "Other brand",
    ] {
        assert!(html.contains(visible), "missing public field {visible}");
    }
    for private in [
        "<script>alert(1)</script>",
        "Excluded release",
        "secret-release-note",
        "other-private-note",
        "2001-02-03",
        "987654",
        "USD",
        "secret-filter-location",
        "secret-filter-tag",
        "11111111111111111111111111111111",
        "22222222222222222222222222222222",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        csrf,
        "csrf",
    ] {
        assert!(!html.contains(private), "private value leaked: {private}");
    }
}

#[tokio::test]
async fn print_rechecks_session_and_filter_version_after_read() {
    for logout in [true, false] {
        let (server, started, resume) = paused_collection().await;
        let cookie = server.login().await;
        let page = server.send("GET /owner", &cookie, "", 200).await;
        let csrf = csrf_value(&page);
        let read = server.send(
            "GET /owner/print/0",
            &cookie,
            "",
            if logout { 401 } else { 409 },
        );
        let change = async {
            timeout(Duration::from_secs(3), started.notified())
                .await
                .unwrap();
            let headers = format!("{}{cookie}", server.origin());
            if logout {
                server
                    .send("POST /owner/logout", &headers, &format!("csrf={csrf}"), 303)
                    .await;
            } else {
                server
                    .filters(
                        &headers,
                        &serde_json::json!({"csrf":csrf,"clear":true}).to_string(),
                        303,
                    )
                    .await;
            }
            resume.notify_one();
        };
        let (reply, ()) = tokio::join!(read, change);
        assert!(!reply.contains("Private sample") && !reply.contains(csrf));
    }
}
