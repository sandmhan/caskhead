//! F02 (#7): a collection read must not outlive its applied filter selection.
use super::{Server, csrf_value, paused_collection, rendered_filter};
use serde_json::json;
use std::time::Duration;
use tokio::time::timeout;

const FIRST: &str = "GET /owner/collection";
const SECOND: &str = "GET /owner/collection/2";
const NONMATCHING_SEARCH: &str = "Unlisted fixture";

#[tokio::test]
async fn filter_change_during_collection_read_requires_fresh_first_page() {
    super::legacy_ui!(filter_change_during_collection_read_requires_fresh_first_page);
    let (server, started, resume) = paused_collection().await;
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&account);
    let headers = format!("{}{cookie}", server.origin());

    let read = server.send(FIRST, &cookie, "", 409);
    let change = async {
        timeout(Duration::from_secs(3), started.notified())
            .await
            .unwrap();
        apply_search(&server, &headers, csrf).await;
        resume.notify_one();
    };
    let (reply, ()) = tokio::join!(read, change);
    assert_filter_conflict(&reply, csrf);

    let fresh = server.send(FIRST, &cookie, "", 200).await;
    assert!(fresh.contains(">Results · Page 1</p>"));
    assert_eq!(rendered_filter(&fresh, "search"), NONMATCHING_SEARCH);
    assert!(fresh.contains("No bottles on this page."));
    assert!(!fresh.contains("Private sample"));
}

#[tokio::test]
async fn changing_then_clearing_filters_invalidates_in_flight_numbered_page() {
    super::legacy_ui!(changing_then_clearing_filters_invalidates_in_flight_numbered_page);
    let (server, started, resume) = paused_collection().await;
    // The paused pool has not connected. Use a separate connection to add 25
    // purchases to its one existing bottle so page two can leak a real card.
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM ids WHERE n<25)
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location)
         SELECT unhex(printf('%032x',n)),zeroblob(16),750,750,'sealed',
                CASE WHEN n=25 THEN 'Second-page shelf' END FROM ids;",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&account);
    let headers = format!("{}{cookie}", server.origin());
    let read = server.send(SECOND, &cookie, "", 409);
    let change_and_clear = async {
        timeout(Duration::from_secs(3), started.notified())
            .await
            .unwrap();
        apply_search(&server, &headers, csrf).await;
        let clear = json!({"csrf": csrf, "clear": true});
        server.filters(&headers, &clear.to_string(), 303).await;
        resume.notify_one();
    };
    let (reply, ()) = tokio::join!(read, change_and_clear);
    assert_filter_conflict(&reply, csrf);
    assert!(!reply.contains("Second-page shelf"));

    let first = server.send(FIRST, &cookie, "", 200).await;
    assert!(first.contains(">Results · Page 1</p>"));
    assert!(rendered_filter(&first, "search").is_empty());
    assert_eq!(first.matches("<h2>Private sample</h2>").count(), 25);
    assert!(first.contains(r#"href="/owner/collection/2">Next page"#));
    let second = server.send(SECOND, &cookie, "", 200).await;
    assert!(second.contains(">Results · Page 2</p>"));
    assert!(second.contains(">Location: Second-page shelf</p>"));
}

#[tokio::test]
async fn logout_takes_precedence_over_in_flight_collection_filter_change() {
    super::legacy_ui!(logout_takes_precedence_over_in_flight_collection_filter_change);
    let (server, started, resume) = paused_collection().await;
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&account);
    let headers = format!("{}{cookie}", server.origin());

    let read = server.send(FIRST, &cookie, "", 401);
    let change_and_logout = async {
        timeout(Duration::from_secs(3), started.notified())
            .await
            .unwrap();
        apply_search(&server, &headers, csrf).await;
        server
            .send("POST /owner/logout", &headers, &format!("csrf={csrf}"), 303)
            .await;
        resume.notify_one();
    };
    let (reply, ()) = tokio::join!(read, change_and_logout);
    assert!(reply.contains("<h1>Sign-in required</h1>"));
    assert!(!reply.contains("Collection filters changed"));
    assert_no_private_collection(&reply, csrf);
}

async fn apply_search(server: &Server, headers: &str, csrf: &str) {
    let filters = json!({"csrf": csrf, "search": NONMATCHING_SEARCH, "kind": "",
        "location": "", "tag": "", "status": "", "sort": "name", "archived": false});
    server.filters(headers, &filters.to_string(), 303).await;
}

fn assert_filter_conflict(reply: &str, csrf: &str) {
    assert!(reply.contains("<h1>Collection filters changed</h1>"));
    assert!(reply.contains(r#"<a href="/owner/collection">Try the first page</a>"#));
    assert_no_private_collection(reply, csrf);
}

fn assert_no_private_collection(reply: &str, csrf: &str) {
    for private in [
        "Private sample",
        NONMATCHING_SEARCH,
        "Bottle ID:",
        "Release ID:",
        r#"id="results""#,
        r#"name="csrf""#,
    ] {
        assert!(
            !reply.contains(private),
            "unexpected collection markup or fixture: {private}"
        );
    }
    assert!(!reply.contains(csrf), "response disclosed the CSRF token");
}
