use super::{Server, csrf_value, logout_during_owner_read};

const GET: &str = "GET /owner/dashboard";

#[tokio::test]
async fn dashboard_reads_the_whole_collection_and_keeps_unknowns_separate() {
    let server = Server::start().await;
    let denied = server.send(GET, "", "", 401).await;
    assert!(denied.contains("<h1>Sign-in required</h1>"));
    assert!(!denied.contains("Acquisition cost"));

    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    assert!(account.contains(r#"<a href="/owner/dashboard">View dashboard</a>"#));
    let collection = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(collection.contains(r#"href="/owner/dashboard""#));
    let empty = server.send(GET, &cookie, "", 200).await;
    assert!(empty.contains(r#"href="/owner/new""#));
    for label in [
        "No recent entries.",
        "No bottles in this inventory.",
        "No known acquisition costs.",
        "No known categories to display.",
        "No tasting notes.",
    ] {
        assert!(empty.contains(label), "missing: {label}");
    }
    assert!(empty.contains("/owner/history.js") && empty.contains("/owner/collection.css"));
    assert!(!empty.contains(csrf_value(&account)));
    server
        .send("GET /owner/dashboard?scope=all", &cookie, "", 400)
        .await;

    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO distillery(id,name) VALUES(zeroblob(16),'<b>still');
         INSERT INTO release(id,name,type,abv_bp) VALUES
           (zeroblob(16),'<strong>Rye</strong> & oak','<Rye>',5000),
           (unhex(printf('%032x', 1)),'Unknown sample',NULL,NULL),
           (unhex(printf('%032x', 2)),'Archived sample','Excluded',4000);
         UPDATE release SET distillery_id=zeroblob(16),revision=revision+1 WHERE id=zeroblob(16);
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,cost_minor,currency,archive_at) VALUES
           (zeroblob(16),zeroblob(16),700,700,'sealed',0,'USD',NULL),
           (unhex(printf('%032x', 1)),zeroblob(16),700,0,'finished',125,'JPY',NULL),
           (unhex(printf('%032x', 2)),unhex(printf('%032x', 1)),700,700,'sealed',NULL,NULL,NULL),
           (unhex(printf('%032x', 3)),unhex(printf('%032x', 2)),700,700,'sealed',999,'EUR','2024-02-02');
         INSERT INTO tasting(id,bottle_id,date,rating,nose) VALUES
           (zeroblob(16),zeroblob(16),'2024-02-01',0,'Private observation'),
           (unhex(printf('%032x', 1)),unhex(printf('%032x', 2)),'2024-02-01',NULL,NULL),
           (unhex(printf('%032x', 2)),unhex(printf('%032x', 3)),'2024-02-01',100,NULL);
         INSERT INTO tasting_tag(tasting_id,tag) VALUES (zeroblob(16),'<b>oak');",
    )
    .execute(&pool)
    .await
    .unwrap();
    server
        .filters(
            &format!("{}{cookie}", server.origin()),
            &serde_json::json!({
                "csrf": csrf_value(&account), "search": "does not match", "kind": "",
                "location": "", "tag": "", "status": "", "sort": "name", "archived": true,
            })
            .to_string(),
            303,
        )
        .await;

    let page = server.send(GET, &cookie, "", 200).await;
    for expected in [
        "<h1>Collection dashboard</h1>",
        "<caption>Recent entries</caption>",
        "&lt;strong&gt;Rye&lt;/strong&gt; &amp; oak",
        r#"scope="row">Total</th><td>3</td>"#,
        r#"scope="row">Finished</th><td>1</td>"#,
        "Purchases with unknown cost: 1.",
        "JPY</th><td>1</td><td>125</td>",
        "USD</th><td>1</td><td>0</td>",
        "Mean US proof</th><td>100.00</td>",
        "Unknown proof</th><td>1</td>",
        "&lt;Rye&gt;</th><td>2 ",
        "Unknown category</th><td>1</td>",
        "Unknown distillery</th><td>1</td>",
        "&lt;b&gt;still",
        "<meter aria-hidden=\"true\"",
        "Unrated</th><td>1</td>",
        "0.0</th><td>1</td>",
        "&lt;b&gt;oak</th><td>1 ",
    ] {
        assert!(page.contains(expected), "missing: {expected}");
    }
    for absent in [
        "<strong>Rye</strong>",
        "<b>",
        "Archived sample",
        "EUR",
        "10.0</th>",
        "Private observation",
        csrf_value(&account),
    ] {
        assert!(!page.contains(absent));
    }
}

#[tokio::test]
async fn dashboard_rechecks_logout_after_database_wait() {
    let denied = logout_during_owner_read(GET, "").await;
    assert!(denied.contains("<h1>Sign-in required</h1>"));
    assert!(!denied.contains("Private sample") && !denied.contains("Collection dashboard"));
}

#[tokio::test]
async fn dashboard_storage_failure_does_not_render_a_partial_report() {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    pool.close().await;
    let failure = server.send(GET, &cookie, "", 500).await;
    assert!(failure.contains("<h1>Dashboard unavailable</h1>"));
    assert!(failure.contains("href=\"/owner\""));
    assert!(!failure.contains("<table") && !failure.contains("sqlx"));
}
