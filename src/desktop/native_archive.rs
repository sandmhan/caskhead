//! F01/N03 (#204, #7): recover native bottle archive and restore after lost replies.
use super::*;
use crate::{
    application::{bottle, bottle_revision},
    domain::{Bottle, BottleId},
};
use serde_json::{Value, json};

const BOTTLE: &str = "11111111111111111111111111111111";
const PEER: &str = "22222222222222222222222222222222";
const TARGET_ID: BottleId = BottleId([0x11; 16]);
const PEER_ID: BottleId = BottleId([0x22; 16]);

#[tokio::test]
async fn native_archive_and_restore_lost_replies_survive_restart_without_replay() {
    legacy_ui!(native native_archive_and_restore_lost_replies_survive_restart_without_replay);
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle(id, release_id, purchase_date, cost_minor, currency,
                            capacity_ml, remaining_ml, status, location)
         VALUES (x'11111111111111111111111111111111', zeroblob(16),
                 '2024-01-02', 3400, 'USD', 700, 300, 'opened', 'First shelf'),
                (x'22222222222222222222222222222222', zeroblob(16),
                 '2024-02-03', 2500, 'USD', 500, 500, 'sealed', 'Second shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let original = bottle(&pool, TARGET_ID).await.unwrap();
    let peer = bottle(&pool, PEER_ID).await.unwrap();

    let desktop = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", desktop.credential());
    let service = TowerToHyperService::new(desktop.router(8080, &pool).unwrap());
    let page = collection_page(&service, &cookie).await;
    assert_action(&page, BOTTLE, "1", "archive");
    let archive_csrf = collection_csrf(&page);
    discard_success(
        &service,
        archive_request(&cookie, archive_csrf, "1", "archive"),
    )
    .await;
    drop(desktop);
    drop(service);
    pool.close().await;
    drop(pool);

    // Reuse the origin so stale authority cannot be rejected just because the port changed.
    let pool = crate::storage::open(dir.path()).await.unwrap();
    let desktop = DesktopAccess::new().unwrap();
    let restore_cookie = format!("{COOKIE}={}", desktop.credential());
    let service = TowerToHyperService::new(desktop.router(8080, &pool).unwrap());
    assert_old_authority_rejected(
        &service,
        &cookie,
        archive_csrf,
        &restore_cookie,
        "2",
        "restore",
    )
    .await;
    let page = collection_page(&service, &restore_cookie).await;
    assert!(!page.contains(&format!("Bottle ID: {BOTTLE}</p>")));
    assert_action(&page, PEER, "1", "archive");
    let restore_csrf = collection_csrf(&page);
    let filters = post_json(
        "/owner/filters",
        &restore_cookie,
        json!({"csrf": restore_csrf, "search": "", "kind": "", "location": "", "tag": "",
               "status": "", "sort": "name", "archived": true}),
    );
    let response = service.call(filters).await.unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::LOCATION], COLLECTION);
    let included = collection_page(&service, &restore_cookie).await;
    assert!(included.contains(r#"<li class="filter-chip">Include archived bottles</li>"#));
    assert!(included.contains("Archived · Opened · 300 of 700 mL remaining"));
    assert_action(&included, BOTTLE, "2", "restore");
    assert_action(&included, PEER, "1", "archive");
    let archived = Bottle {
        archived: true,
        revision: 2,
        ..original.clone()
    };
    assert_eq!(bottle(&pool, TARGET_ID).await.unwrap(), archived);
    let restore_csrf = collection_csrf(&included);
    discard_success(
        &service,
        archive_request(&restore_cookie, restore_csrf, "2", "restore"),
    )
    .await;
    drop(desktop);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let desktop = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", desktop.credential());
    let service = TowerToHyperService::new(desktop.router(8080, &pool).unwrap());
    assert_old_authority_rejected(
        &service,
        &restore_cookie,
        restore_csrf,
        &cookie,
        "3",
        "archive",
    )
    .await;
    let page = collection_page(&service, &cookie).await;
    assert!(page.contains(">Opened · 300 of 700 mL remaining (43%)</p>"));
    assert!(!page.contains("Archived ·"));
    assert!(!page.contains(r#"id="applied-filters-label""#));
    // The hidden Add another template also mentions a proposed Bottle ID.
    assert_eq!(page.matches(r#"<li class="bottle-card">"#).count(), 2);
    assert_action(&page, BOTTLE, "3", "archive");
    assert_action(&page, PEER, "1", "archive");
    let csrf = collection_csrf(&page);
    // The original archive would be valid again for this active bottle except for its revision.
    // Refresh only authority, not the revisions of either completed confirmation.
    for (revision, action) in [("1", "archive"), ("2", "restore")] {
        let reply = service
            .call(archive_request(&cookie, csrf, revision, action))
            .await
            .unwrap();
        assert_eq!(reply.status(), StatusCode::CONFLICT, "replayed {action}");
    }
    assert_eq!(
        bottle_revision(&pool, TARGET_ID, 1).await.unwrap(),
        original
    );
    assert_eq!(
        bottle_revision(&pool, TARGET_ID, 2).await.unwrap(),
        archived
    );
    assert_eq!(
        bottle(&pool, TARGET_ID).await.unwrap(),
        Bottle {
            revision: 3,
            ..original
        }
    );
    assert_eq!(bottle(&pool, PEER_ID).await.unwrap(), peer);
    let history: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle_history")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(history, 2);
}

fn post_json(path: &str, cookie: &str, body: Value) -> Request<Body> {
    Request::post(path)
        .header(header::HOST, HOST)
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn archive_request(cookie: &str, csrf: &str, revision: &str, action: &str) -> Request<Body> {
    post_json(
        "/owner/archive",
        cookie,
        json!({"csrf": csrf, "confirm": true, "bottle": BOTTLE, "revision": revision, "action": action}),
    )
}

async fn discard_success(service: &TowerToHyperService<Router>, request: Request<Body>) {
    let reply = service.call(request).await.unwrap();
    assert_eq!(reply.status(), StatusCode::SEE_OTHER);
    assert_eq!(reply.headers()[header::LOCATION], COLLECTION);
    // The router committed. The test observes success but drops the reply instead of delivering it.
    drop(reply);
}

async fn assert_old_authority_rejected(
    service: &TowerToHyperService<Router>,
    old_cookie: &str,
    old_csrf: &str,
    cookie: &str,
    revision: &str,
    action: &str,
) {
    assert_eq!(
        service
            .call(read(COLLECTION, Some(old_cookie)))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    for (cookie, expected) in [
        (old_cookie, StatusCode::UNAUTHORIZED),
        (cookie, StatusCode::FORBIDDEN),
    ] {
        let denied = service
            .call(archive_request(cookie, old_csrf, revision, action))
            .await
            .unwrap();
        assert_eq!(denied.status(), expected);
    }
}

async fn collection_page(service: &TowerToHyperService<Router>, cookie: &str) -> String {
    let reply = service.call(read(COLLECTION, Some(cookie))).await.unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    assert_eq!(reply.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(reply.into_body(), 128 * 1024).await.unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains(NATIVE_ROOT));
    html
}

fn collection_csrf(html: &str) -> &str {
    html.split_once(r#"action="/owner/filters""#)
        .unwrap()
        .1
        .split_once(r#"name="csrf" value=""#)
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
}

fn assert_action(html: &str, id: &str, revision: &str, action: &str) {
    assert_eq!(html.matches(&format!("Bottle ID: {id}</p>")).count(), 1);
    assert!(html.contains(&format!(
        r#"data-archive="{id}" data-revision="{revision}" data-action="{action}""#
    )));
}
