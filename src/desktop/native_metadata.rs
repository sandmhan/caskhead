//! F03/N03: recover a confirmed metadata save after its native reply is lost.
use super::*;
use serde_json::{Value, json};

const METADATA: &str = "/owner/metadata";
const SELECTED: &str = "00000000000000000000000000000000";
const SIBLING: &str = "11111111111111111111111111111111";

async fn collection_csrf(
    service: &TowerToHyperService<Router>,
    cookie: &str,
    selected_revision: &str,
) -> String {
    let page = service.call(read(COLLECTION, Some(cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains(NATIVE_ROOT));
    for (id, revision) in [(SELECTED, selected_revision), (SIBLING, "1")] {
        assert_eq!(html.matches(&format!("Bottle ID: {id}")).count(), 1);
        assert!(html.contains(&format!(
            r#"data-metadata="{id}" data-revision="{revision}""#
        )));
    }
    html.split_once(r#"name="csrf" value=""#)
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
        .to_owned()
}

#[tokio::test]
async fn native_metadata_lost_reply_survives_restart_without_replay() {
    legacy_ui!(native native_metadata_lost_reply_survives_restart_without_replay);
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle(id, release_id, capacity_ml, remaining_ml, status,
                            location, purchase_date, cost_minor, currency) VALUES
         (zeroblob(16), zeroblob(16), 750, 750, 'sealed', 'West shelf', NULL, NULL, NULL),
         (x'11111111111111111111111111111111', zeroblob(16), 700, 700, 'sealed',
          'East shelf', '2024-01-02', 4200, 'USD');
         INSERT INTO bottle_metadata(bottle_id, revision) VALUES (x'11111111111111111111111111111111', 1);
         INSERT INTO bottle_tag(bottle_id, revision, tag) VALUES (x'11111111111111111111111111111111', 1, 'east');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let snapshot = |path: &str, cookie: &str, csrf: &str, bottle: &str, revision: &str| {
        Request::get(path)
            .header(header::HOST, HOST)
            .header(header::COOKIE, cookie)
            .header("x-caskhead-csrf", csrf)
            .header("x-caskhead-bottle", bottle)
            .header("x-caskhead-revision", revision)
            .body(Body::empty())
            .unwrap()
    };
    let save = |cookie: &str, csrf: &str| {
        let edit = json!({
            "csrf": csrf, "confirm": true, "bottle": SELECTED, "revision": "1",
            "tags": [" Oak ", "GIFT", "Gift"],
            "fields": [[" Signed ", "flag", "false"], ["Count", "integer", "9007199254740993"],
                       ["Batch", "text", "001"], ["Note", "text", "Chêne\n& cask"]]
        });
        Request::post(METADATA)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(edit.to_string()))
            .unwrap()
    };

    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let old_csrf = collection_csrf(&service, &old_cookie, "1").await;
    let saved = service.call(save(&old_cookie, &old_csrf)).await.unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    assert_eq!(saved.headers()[header::LOCATION], COLLECTION);
    // The write committed, but the client never received the response.
    drop(saved);
    drop(service);
    drop(first);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    for (session, denied) in [
        (old_cookie.as_str(), StatusCode::UNAUTHORIZED),
        (cookie.as_str(), StatusCode::FORBIDDEN),
    ] {
        for request in [
            snapshot(METADATA, session, &old_csrf, SELECTED, "2"),
            save(session, &old_csrf),
        ] {
            assert_eq!(service.call(request).await.unwrap().status(), denied);
        }
    }

    let csrf = collection_csrf(&service, &cookie, "2").await;
    assert_eq!(
        service.call(save(&cookie, &csrf)).await.unwrap().status(),
        StatusCode::CONFLICT,
        "fresh credentials must not make the reviewed revision replayable"
    );
    for (path, bottle, revision, expected) in [
        (
            METADATA,
            SELECTED,
            "2",
            json!({"tags": ["gift", "oak"], "fields": [
                ["Batch", "text", "001"], ["Count", "integer", "9007199254740993"],
                ["Note", "text", "Chêne\n& cask"], ["Signed", "flag", "false"]
            ]}),
        ),
        (
            METADATA,
            SIBLING,
            "1",
            json!({"tags": ["east"], "fields": []}),
        ),
        (
            "/owner/acquisition",
            SIBLING,
            "1",
            json!({"location": "East shelf", "purchase_date": "2024-01-02",
                   "cost_minor": "4200", "currency": "USD"}),
        ),
    ] {
        let response = service
            .call(snapshot(path, &cookie, &csrf, bottle, revision))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path} for {bottle}");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        let actual: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(actual, expected, "{path} for {bottle}");
    }
}
