//! F04/N03: recover a native purchase edit after its successful reply is lost.
use super::*;
use serde_json::{Value, json};

const ACQUISITION: &str = "/owner/acquisition";
const RELEASE: &str = "00000000000000000000000000000000";
const BOTTLE: &str = "11111111111111111111111111111111";
const SIBLING: &str = "22222222222222222222222222222222";

type NativeService = TowerToHyperService<axum::Router>;

async fn collection_csrf(service: &NativeService, cookie: &str, revision: &str) -> String {
    let page = service.call(read(COLLECTION, Some(cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 128 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    assert!(html.contains(NATIVE_ROOT));
    assert_eq!(html.matches(&format!("Release ID: {RELEASE}")).count(), 2);
    for (id, revision) in [(BOTTLE, revision), (SIBLING, "1")] {
        assert!(html.contains(&format!("Bottle ID: {id}")));
        assert!(html.contains(&format!(
            r#"data-purchase="{id}" data-revision="{revision}""#
        )));
    }
    html.split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .to_owned()
}

fn selected(cookie: &str, csrf: &str, id: &str, revision: &str) -> Request<Body> {
    Request::get(ACQUISITION)
        .header(header::HOST, HOST)
        .header(header::COOKIE, cookie)
        .header("x-caskhead-csrf", csrf)
        .header("x-caskhead-bottle", id)
        .header("x-caskhead-revision", revision)
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn native_acquisition_lost_reply_survives_restart_without_replay() {
    legacy_ui!(native native_acquisition_lost_reply_survives_restart_without_replay);
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status,
                             purchase_date, cost_minor, currency, location) VALUES
         (x'11111111111111111111111111111111', zeroblob(16), 700, 700, 'sealed',
          '2024-01-02', 3400, 'USD', 'First shelf'),
         (x'22222222222222222222222222222222', zeroblob(16), 700, 700, 'sealed',
          '2024-03-04', 0, 'JPY', 'Sibling shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let old_csrf = collection_csrf(&service, &old_cookie, "1").await;
    let proposed = json!({
        "purchase_date": "2024-02-29", "cost_minor": "9223372036854775807",
        "currency": "CAD", "location": " Shelf <A> & Bin\nLower "
    });
    let post = |cookie: &str, csrf: &str| {
        let mut edit = proposed.clone();
        edit["csrf"] = csrf.into();
        edit["confirm"] = true.into();
        edit["bottle"] = BOTTLE.into();
        edit["revision"] = "1".into();
        Request::post(ACQUISITION)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(edit.to_string()))
            .unwrap()
    };
    let saved = service.call(post(&old_cookie, &old_csrf)).await.unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // The save committed; simulate the native client never receiving this reply.
    drop(saved);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    for (credential, expected) in [
        (old_cookie.as_str(), StatusCode::UNAUTHORIZED),
        (cookie.as_str(), StatusCode::FORBIDDEN),
    ] {
        for request in [
            selected(credential, &old_csrf, BOTTLE, "2"),
            post(credential, &old_csrf),
        ] {
            assert_eq!(service.call(request).await.unwrap().status(), expected);
        }
    }
    let csrf = collection_csrf(&service, &cookie, "2").await;
    assert_eq!(
        service.call(post(&cookie, &csrf)).await.unwrap().status(),
        StatusCode::CONFLICT
    );

    let sibling = json!({
        "purchase_date": "2024-03-04", "cost_minor": "0",
        "currency": "JPY", "location": "Sibling shelf"
    });
    for (id, revision, expected) in [(BOTTLE, "2", proposed), (SIBLING, "1", sibling)] {
        let response = service
            .call(selected(&cookie, &csrf, id, revision))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "bottle {id}");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let actual: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(actual, expected, "bottle {id}");
    }
}
