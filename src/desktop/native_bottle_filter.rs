//! Native owner recovery by exact physical bottle ID (F02, N03; #204).
use super::*;
use serde_json::{Value, json};

const FIRST: &str = "00112233445546778899aabbccddeeff";
const SECOND: &str = "11112233445546778899aabbccddeeff";
type NativeService = TowerToHyperService<axum::Router>;

fn filter_request(cookie: &str, body: Value) -> Request<Body> {
    Request::post("/owner/filters")
        .header(header::HOST, HOST)
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn selection(csrf: &str, id: &str) -> Value {
    json!({
        "csrf": csrf, "bottle_id": id, "search": "synthetic", "kind": "",
        "location": "North", "tag": "", "status": "sealed", "sort": "name",
        "archived": false
    })
}

async fn collection(service: &NativeService, cookie: &str) -> String {
    let response = service.call(read(COLLECTION, Some(cookie))).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(response.into_body(), 128 * 1024).await.unwrap();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains(NATIVE_ROOT));
    html
}

fn assert_ids(html: &str, expected: &[&str]) {
    let cards = html
        .split_once(r#"<ul class="cellar-grid" role="list">"#)
        .map_or("", |(_, grid)| grid.split_once("</ul>").unwrap().0);
    let ids: Vec<_> = cards
        .split(r#"<p class="bottle-id">Bottle ID: "#)
        .skip(1)
        .map(|rest| rest.split_once("</p>").unwrap().0)
        .collect();
    assert_eq!(ids, expected);
}

#[tokio::test]
async fn native_exact_bottle_filter_is_validated_and_window_local() {
    legacy_ui!(native native_exact_bottle_filter_is_validated_and_window_local);
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), 'Synthetic rye');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location) VALUES
         (x'00112233445546778899aabbccddeeff', zeroblob(16), 700, 700, 'sealed', 'North'),
         (x'11112233445546778899aabbccddeeff', zeroblob(16), 700, 700, 'sealed', 'North');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let first = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let start = collection(&service, &cookie).await;
    assert_ids(&start, &[FIRST, SECOND]);
    assert!(start.contains("Bottle ID: 0…ddeeff</summary>"));
    assert!(start.contains("Bottle ID: 1…ddeeff</summary>"));
    let csrf = start
        .split_once(r#"action="/owner/filters""#)
        .unwrap()
        .1
        .split_once(r#"name="csrf" value=""#)
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0;

    let response = service
        .call(filter_request(&cookie, selection(csrf, SECOND)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    // The ID is session state, not a URL or redirect parameter.
    assert_eq!(response.headers()[header::LOCATION], COLLECTION);
    let applied = collection(&service, &cookie).await;
    assert_ids(&applied, &[SECOND]);
    assert!(applied.contains(&format!(
        r#"<li class="filter-chip"><details class="bottle-id-reference"><summary>Bottle ID: …{}</summary><p class="bottle-id">Bottle ID: {SECOND}</p>"#, &SECOND[26..]
    )));

    for invalid in [
        "00112233445546778899AABBCCDDEEFF",
        "00112233445546778899aabbccddeef",
        "00112233445546778899aabbccddeefg",
    ] {
        let response = service
            .call(filter_request(&cookie, selection(csrf, invalid)))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{invalid}"
        );
        assert_ids(&collection(&service, &cookie).await, &[SECOND]);
    }

    // A new native window does not inherit the first window's selection.
    let fresh = DesktopAccess::new().unwrap();
    let fresh_cookie = format!("{COOKIE}={}", fresh.credential());
    let fresh_service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    assert_ids(
        &collection(&fresh_service, &fresh_cookie).await,
        &[FIRST, SECOND],
    );
    assert_ids(&collection(&service, &cookie).await, &[SECOND]);

    // Readback by ID alone must not mistake a missing purchase for an empty shelf.
    let mut missing = selection(csrf, "00000000000000000000000000000000");
    for field in ["search", "location", "status"] {
        missing[field] = json!("");
    }
    let response = service
        .call(filter_request(&cookie, missing))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::LOCATION], COLLECTION);
    let empty = collection(&service, &cookie).await;
    assert_ids(&empty, &[]);
    assert!(empty.contains("No bottles match these filters."));
    assert!(!empty.contains("Your active shelf is empty."));

    let response = service
        .call(filter_request(
            &cookie,
            json!({"csrf": csrf, "clear": true}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::LOCATION], COLLECTION);
    assert_ids(&collection(&service, &cookie).await, &[FIRST, SECOND]);
}
