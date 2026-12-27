//! F02/F03: session filters reset on restart, but purchase metadata does not.
use super::{Server, csrf_value, rendered_filter};
use caskhead::{application::bottle_metadata, domain::BottleId, storage};
use serde_json::{Value, json};

const FIRST: &str = "GET /owner/collection";
const SECOND: &str = "GET /owner/collection/2";
const EDITED: u128 = 26;

#[tokio::test]
async fn restarted_collection_filters_use_current_purchase_tags() {
    super::legacy_ui!(restarted_collection_filters_use_current_purchase_tags);
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    // One release, 28 distinct purchases. After the edit, 25 and 26 tie
    // across the page boundary; 27 matches only the tag and 28 only the location.
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES (zeroblob(16),'Synthetic shared rye');
         WITH RECURSIVE purchases(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM purchases WHERE n<28)
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location)
         SELECT unhex(printf('%032x',n)),zeroblob(16),750,
                CASE WHEN n IN (25,26) THEN 500 ELSE 500-n END,'opened',
                CASE WHEN n=27 THEN 'Other shelf' ELSE 'Upper shelf' END FROM purchases;
         INSERT INTO bottle_metadata SELECT id,revision FROM bottle;
         INSERT INTO bottle_tag SELECT bottle_id,revision,CASE hex(bottle_id)
             WHEN printf('%032X',26) THEN 'smoke'
             WHEN printf('%032X',28) THEN 'oak-aged'
             ELSE 'oak' END FROM bottle_metadata;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut server = Server::with_pool(dir, pool.clone()).await;
    let old_cookie = server.login().await;
    let page = server.send(FIRST, &old_cookie, "", 200).await;
    let old_csrf = csrf_value(&page);
    let old_headers = format!("{}{old_cookie}", server.origin());
    let old_selection = combined_filter(old_csrf, "Oak");
    apply(&server, &old_headers, &old_selection).await;
    let before_edit = server.send(FIRST, &old_cookie, "", 200).await;
    assert_combined(&before_edit);
    assert_purchases(&before_edit, (1..=24).rev().chain([25]));
    assert!(!before_edit.contains("Next page"));

    let bottle = format!("{EDITED:032x}");
    let fields = json!([["Batch", "text", "001"]]);
    let edit = json!({"csrf": old_csrf, "confirm": true, "bottle": bottle,
        "revision": "1", "tags": ["Oak"], "fields": fields});
    server
        .request(
            "POST /owner/metadata",
            &old_headers,
            "application/json",
            edit.to_string(),
            303,
        )
        .await;
    let active = server.send(SECOND, &old_cookie, "", 200).await;
    assert_combined(&active);
    assert_purchases(&active, [EDITED]);

    // No logout or clear: stop the signed-in listener and close SQLite.
    server.task.abort();
    assert!((&mut server.task).await.unwrap_err().is_cancelled());
    let dir = std::mem::replace(&mut server.dir, tempfile::tempdir().unwrap());
    drop(server);
    pool.close().await;
    drop(pool);

    let pool = storage::open(dir.path()).await.unwrap();
    let server = Server::with_pool(dir, pool.clone()).await;
    let denied = server.send(SECOND, &old_cookie, "", 401).await;
    assert!(!denied.contains(old_csrf) && !denied.contains("Synthetic shared rye"));
    let cookie = server.login().await;
    let first = server.send(FIRST, &cookie, "", 200).await;
    assert_default_first(&first);
    let csrf = csrf_value(&first);
    let origin = server.origin();
    server.send(FIRST, &old_cookie, "", 401).await;
    server
        .filters(
            &format!("{origin}{old_cookie}"),
            &old_selection.to_string(),
            401,
        )
        .await;
    let headers = format!("{origin}{cookie}");
    server
        .filters(&headers, &old_selection.to_string(), 403)
        .await;

    let metadata = server
        .send(
            "GET /owner/metadata",
            &format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {bottle}\r\nX-Caskhead-Revision: 2\r\n"),
            "",
            200,
        )
        .await;
    let current: Value = serde_json::from_str(metadata.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(current, json!({"tags": ["oak"], "fields": fields}));
    let historical = bottle_metadata(&pool, BottleId(EDITED.to_be_bytes()), 1)
        .await
        .unwrap();
    assert_eq!(historical.tags().collect::<Vec<_>>(), ["smoke"]);

    apply(&server, &headers, &combined_filter(csrf, "Oak")).await;
    let first = server.send(FIRST, &cookie, "", 200).await;
    assert_combined(&first);
    assert_purchases(&first, (1..=24).rev().chain([25]));
    assert!(first.contains(r#"href="/owner/collection/2">Next page"#));
    let second = server.send(SECOND, &cookie, "", 200).await;
    assert_combined(&second);
    assert_purchases(&second, [EDITED]);
    assert!(second.contains("Previous page") && !second.contains("Next page"));

    apply(&server, &headers, &combined_filter(csrf, "Smoke")).await;
    let empty = server.send(FIRST, &cookie, "", 200).await;
    assert_eq!(rendered_filter(&empty, "tag"), "Smoke");
    assert_purchases(&empty, []);
    assert!(empty.contains("No bottles on this page.") && !empty.contains("Next page"));

    apply(&server, &headers, &json!({"csrf": csrf, "clear": true})).await;
    let first = server.send(FIRST, &cookie, "", 200).await;
    assert_default_first(&first);
    let second = server.send(SECOND, &cookie, "", 200).await;
    assert_purchases(&second, 26..=28);
    pool.close().await;
}

fn combined_filter(csrf: &str, tag: &str) -> Value {
    json!({"csrf": csrf, "search": "", "kind": "", "location": "Upper shelf",
        "tag": tag, "status": "", "sort": "remaining", "archived": false})
}

async fn apply(server: &Server, headers: &str, selection: &Value) {
    let reply = server.filters(headers, &selection.to_string(), 303).await;
    assert!(reply.contains("location: /owner/collection\r\n"));
}

fn assert_purchases(page: &str, expected: impl IntoIterator<Item = u128>) {
    let ids: Vec<_> = page
        .split(r#" data-bottle=""#)
        .skip(1)
        .map(|attribute| u128::from_str_radix(attribute.split_once('"').unwrap().0, 16).unwrap())
        .collect();
    assert_eq!(ids, expected.into_iter().collect::<Vec<_>>());
}

fn assert_combined(page: &str) {
    assert_eq!(rendered_filter(page, "tag"), "Oak");
    assert_eq!(rendered_filter(page, "location"), "Upper shelf");
    assert!(page.contains(r#"name="sort" value="remaining" checked"#));
}

fn assert_default_first(page: &str) {
    assert_purchases(page, 1..=25);
    assert_eq!(rendered_filter(page, "tag"), "");
    assert_eq!(rendered_filter(page, "location"), "");
    assert!(page.contains(r#"name="sort" value="name" checked"#));
    assert!(!page.contains("applied-filters"));
}
