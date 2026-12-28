use super::{Server, csrf_value, logout_during_owner_read, offline_assets};

const GET: &str = "GET /owner/dashboard";
const ASSETS: [&str; 3] = [
    "/owner/bottle-id.js",
    "/owner/collection.css",
    "/owner/history.js",
];

fn assert_dashboard_shell(html: &str, heading: &str) {
    let (_, body) = html.split_once("<body>").expect("dashboard body");
    let (header, content) = body.split_once("</header>").expect("cellar header");
    assert!(
        header.starts_with(r#"<header class="cellar-header dashboard"><strong>Caskhead</strong>"#)
    );
    let nav = header
        .split_once(r#"<nav class="cellar-nav" aria-label="Cellar navigation">"#)
        .and_then(|(_, nav)| nav.strip_suffix("</nav>"))
        .expect("labelled cellar navigation");
    let mut links = nav.split_inclusive("</a>").map(str::trim);
    for link in [
        r##"<a class="cellar-skip" href="#dashboard-content">Skip to content</a>"##,
        r#"<a href="/owner/collection">View collection</a>"#,
        r#"<a href="/owner">Owner session</a>"#,
    ] {
        assert_eq!(links.next(), Some(link));
    }
    assert!(links.all(str::is_empty));

    let main = format!(
        r#"<main class="dashboard" id="dashboard-content" tabindex="-1"><h1>{heading}</h1>"#,
    );
    assert!(
        content.trim_start().starts_with(&main),
        "focusable dashboard main and heading"
    );
    assert_eq!(html.matches(r#"id="dashboard-content""#).count(), 1);
}

#[tokio::test]
async fn dashboard_reads_the_whole_collection_and_keeps_unknowns_separate() {
    super::legacy_ui!(dashboard_reads_the_whole_collection_and_keeps_unknowns_separate);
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
    assert_dashboard_shell(&empty, "Collection dashboard");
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
    assert_eq!(offline_assets::check(&server, &empty).await, ASSETS);
    assert!(!empty.contains(csrf_value(&account)));
    server
        .send("GET /owner/dashboard?scope=all", &cookie, "", 400)
        .await;

    populate(&server).await;
    filter(&server, &cookie, &account).await;
    let page = server.send(GET, &cookie, "", 200).await;
    assert_dashboard_shell(&page, "Collection dashboard");
    assert_totals(&page, &account);
}

async fn populate(server: &Server) {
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
}

async fn filter(server: &Server, cookie: &str, account: &str) {
    server
        .filters(
            &format!("{}{cookie}", server.origin()),
            &serde_json::json!({
                "csrf": csrf_value(account), "search": "does not match", "kind": "",
                "location": "", "tag": "", "status": "", "sort": "name", "archived": true,
            })
            .to_string(),
            303,
        )
        .await;
}

fn assert_totals(page: &str, account: &str) {
    for expected in [
        "<caption>Recent entries</caption>",
        "&lt;strong&gt;Rye&lt;/strong&gt; &amp; oak",
        "<dt>Total bottles</dt><dd>3</dd>",
        "<dt>Finished</dt><dd>1</dd>",
        "Purchases with unknown cost: 1.",
        "JPY</th><td>1</td><td>125</td>",
        "USD</th><td>1</td><td>$0.00</td>",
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
        csrf_value(account),
    ] {
        assert!(!page.contains(absent));
    }
}

#[cfg(feature = "owner-ui")]
pub(super) async fn overview() {
    const VIEW: &str = "GET /owner/ui/overview";
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    server.send(VIEW, "", "", 401).await;
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let empty = server.send(VIEW, &cookie, "", 200).await;
    assert!(empty.contains("No bottles in this inventory.") && empty.contains("/owner/new"));
    assert!(!empty.contains("Expand") && !empty.contains("Clear conflicting filters"));
    populate(&server).await;
    let all = server.send(VIEW, &cookie, "", 200).await;
    assert_totals(&all, &account);
    assert!(all.contains("Clear conflicting filters"));
    assert!(all.contains("/owner/ui/assets/owner.css") && all.contains("/owner/dashboard"));
    filter(&server, &cookie, &account).await;
    let filtered = server.send(VIEW, &cookie, "", 200).await;
    assert_eq!(
        all.split_once("<html").unwrap().1,
        filtered.split_once("<html").unwrap().1
    );
    sqlx::raw_sql(
        "INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status)
        VALUES(unhex(printf('%032x', 4)),zeroblob(16),700,75,'opened'),
              (unhex(printf('%032x', 5)),zeroblob(16),700,76,'opened');
        INSERT INTO tasting(id,bottle_id,date,rating)
        VALUES(unhex(printf('%032x', 4)),unhex(printf('%032x', 4)),'2024-02-02',80);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let insight = server.send(VIEW, &cookie, "", 200).await;
    assert!(insight.contains("Showing 1 of 1 open bottles with 75 mL"));
    assert!(insight.contains("received 8.0/10") && insight.contains("</td><td>75</td>"));
    assert!(!insight.contains("</td><td>76</td>"));
    pool.close().await;
    let failure = server.send(VIEW, &cookie, "", 500).await;
    assert!(failure.contains("Overview unavailable") && !failure.contains("<table"));
    let denied = logout_during_owner_read(VIEW, "").await;
    assert!(!denied.contains("Private sample"));
}

#[tokio::test]
async fn dashboard_rechecks_logout_after_database_wait() {
    let denied = logout_during_owner_read(GET, "").await;
    assert!(denied.contains("<h1>Sign-in required</h1>"));
    assert!(!denied.contains("Private sample") && !denied.contains("Collection dashboard"));
}

#[tokio::test]
async fn dashboard_storage_failure_does_not_render_a_partial_report() {
    super::legacy_ui!(dashboard_storage_failure_does_not_render_a_partial_report);
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let cookie = server.login().await;
    pool.close().await;
    let failure = server.send(GET, &cookie, "", 500).await;
    assert_dashboard_shell(&failure, "Dashboard unavailable");
    assert!(failure.contains(r#"<a href="/owner/dashboard">Try the dashboard again</a>"#));
    assert!(!failure.contains("<table") && !failure.contains("sqlx"));
    assert_eq!(offline_assets::check(&server, &failure).await, ASSETS);
}
