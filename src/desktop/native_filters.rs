//! Native router regression for window-local collection filters (#204, #7).
use super::*;
use serde_json::{Value, json};

const PAGE_TWO: &str = "/owner/collection/2";

fn filter_request(cookie: &str, body: Value) -> Request<Body> {
    Request::post("/owner/filters")
        .header(header::HOST, HOST)
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn selection(csrf: &str, location: &str) -> Value {
    json!({
        "csrf": csrf, "search": "cedar", "location": location, "tag": "Oak",
        "kind": "", "status": "", "sort": "remaining", "archived": false
    })
}

async fn apply(service: &TowerToHyperService<Router>, cookie: &str, body: Value) {
    let reply = service.call(filter_request(cookie, body)).await.unwrap();
    assert_eq!(reply.status(), StatusCode::SEE_OTHER);
    assert_eq!(reply.headers()[header::LOCATION], COLLECTION);
}

async fn get_page(service: &TowerToHyperService<Router>, cookie: &str, path: &str) -> String {
    let reply = service.call(read(path, Some(cookie))).await.unwrap();
    assert_eq!(reply.status(), StatusCode::OK, "{path}");
    assert_eq!(reply.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(reply.into_body(), 512 * 1024).await.unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains(NATIVE_ROOT));
    html
}

fn filter_csrf(html: &str) -> &str {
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

fn assert_page(html: &str, page: u8, ids: &[u8], filtered: bool) {
    assert!(html.contains(&format!("Results · Page {page}</p>")));
    assert_eq!(html.contains(r#"id="applied-filters-label""#), filtered);
    let actual: Vec<_> = html
        .match_indices(r#"<p class="bottle-id">Bottle ID: "#)
        .map(|(offset, marker)| html[offset + marker.len()..].split_once("</p>").unwrap().0)
        .collect();
    let expected: Vec<_> = ids.iter().map(|id| format!("{id:032x}")).collect();
    assert_eq!(actual, expected, "bottle IDs on page {page}");
}

async fn assert_paged_selection(
    service: &TowerToHyperService<Router>,
    cookie: &str,
    ids: impl Iterator<Item = u8>,
    filtered: bool,
) {
    let ids: Vec<_> = ids.collect();
    let first = get_page(service, cookie, COLLECTION).await;
    assert_page(&first, 1, &ids[..25], filtered);
    assert!(first.contains(r#"rel="next" href="/owner/collection/2""#));
    let second = get_page(service, cookie, PAGE_TWO).await;
    assert_page(&second, 2, &ids[25..], filtered);
    assert!(second.contains(r#"rel="prev" href="/owner/collection/1""#));
    assert!(!second.contains(r#"rel="next""#));
    if filtered {
        for html in [&first, &second] {
            for chip in [
                "Search: cedar",
                "Location: North",
                "Tag: Oak",
                "Sort: Least remaining",
            ] {
                assert!(html.contains(&format!(r#"<li class="filter-chip">{chip}</li>"#)));
            }
        }
    }
}

#[tokio::test]
async fn native_collection_filters_are_window_scoped_and_reset_after_restart() {
    legacy_ui!(native native_collection_filters_are_window_scoped_and_reset_after_restart);
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    // Each of IDs 1–3 misses just one criterion (search, location, tag).
    // IDs 4–29 match all three: 25 on page one, one on page two.
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Other synthetic malt'),
             (unhex(printf('%032x', 1)), 'Synthetic Cedar');
         WITH RECURSIVE ids(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM ids WHERE n<29)
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location)
         SELECT unhex(printf('%032x', n)),
                CASE WHEN n=1 THEN zeroblob(16) ELSE unhex(printf('%032x', 1)) END,
                750, 750-n, 'opened', CASE WHEN n=2 THEN 'South' ELSE 'North' END
         FROM ids;
         INSERT INTO bottle_metadata SELECT id, revision FROM bottle;
         INSERT INTO bottle_tag SELECT id, revision,
             CASE WHEN id=unhex(printf('%032x', 3)) THEN 'grain' ELSE 'oak' END FROM bottle;",
    )
    .execute(&pool)
    .await
    .unwrap();

    // Reuse the simulated origin so credential rejection cannot be a Host or Origin mismatch.
    let first = DesktopAccess::new().unwrap();
    let peer = DesktopAccess::new().unwrap();
    let first_service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let peer_service = TowerToHyperService::new(peer.router(8080, &pool).unwrap());
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let peer_cookie = format!("{COOKIE}={}", peer.credential());
    let start = get_page(&first_service, &old_cookie, COLLECTION).await;
    let old_csrf = filter_csrf(&start);
    apply(&first_service, &old_cookie, selection(old_csrf, "North")).await;
    assert_paged_selection(&first_service, &old_cookie, (4..=29).rev(), true).await;
    assert_paged_selection(&peer_service, &peer_cookie, 1..=29, false).await;

    drop(first);
    drop(peer);
    drop(first_service);
    drop(peer_service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    let cookie = format!("{COOKIE}={}", fresh.credential());
    for path in [COLLECTION, PAGE_TWO] {
        let denied = service.call(read(path, Some(&old_cookie))).await.unwrap();
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED, "{path}");
        assert_eq!(denied.headers()[header::CACHE_CONTROL], "no-store");
        let body = to_bytes(denied.into_body(), 64 * 1024).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        assert!(!html.contains("Bottle ID:") && !html.contains(r#"name="csrf""#));
    }
    for (cookie, status) in [
        (old_cookie.as_str(), StatusCode::UNAUTHORIZED),
        (cookie.as_str(), StatusCode::FORBIDDEN),
    ] {
        let denied = service
            .call(filter_request(cookie, selection(old_csrf, "North")))
            .await
            .unwrap();
        assert_eq!(denied.status(), status);
    }
    assert_paged_selection(&service, &cookie, 1..=29, false).await;
    let landing = get_page(&service, &cookie, COLLECTION).await;
    let csrf = filter_csrf(&landing);
    apply(&service, &cookie, selection(csrf, "North")).await;
    assert_paged_selection(&service, &cookie, (4..=29).rev(), true).await;

    apply(&service, &cookie, selection(csrf, "Missing shelf")).await;
    let empty = get_page(&service, &cookie, COLLECTION).await;
    assert_page(&empty, 1, &[], true);
    assert!(empty.contains("No bottles match these filters."));
    assert!(!empty.contains(r#"rel="next""#));
    apply(&service, &cookie, json!({"csrf": csrf, "clear": true})).await;
    assert_paged_selection(&service, &cookie, 1..=29, false).await;
}
