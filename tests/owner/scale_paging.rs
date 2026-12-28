//! F02 correctness at the N06 fixture size; this is not a latency benchmark.
use super::{
    Server, csrf_value, rendered_filter,
    scale_fixture::{BOTTLES, id_for_name_rank, seeded},
};
use serde_json::json;

const PAGE_SIZE: u32 = 25;
const MATCH_COUNT: u32 = 500;
const MATCH_STEP: u32 = 20;

#[tokio::test]
async fn owner_collection_pages_and_filters_ten_thousand_bottles() {
    super::legacy_ui!(owner_collection_pages_and_filters_ten_thousand_bottles);
    let server = seeded().await;
    let cookie = server.login().await;
    let first = collection(&server, &cookie, 1).await;
    assert_page(&first, 1, BOTTLES, 1);
    let last = BOTTLES.div_ceil(PAGE_SIZE);
    assert_page(&collection(&server, &cookie, last).await, last, BOTTLES, 1);
    let previous = last - 1;
    assert_page(
        &collection(&server, &cookie, previous).await,
        previous,
        BOTTLES,
        1,
    );

    let csrf = csrf_value(&first);
    let headers = format!("{}{cookie}", server.origin());
    let mut selection = json!({
        "csrf": csrf, "search": "cEdAr", "kind": "", "location": "nOrTh",
        "tag": "oAk", "status": "", "sort": "name", "archived": false
    });
    let reply = server.filters(&headers, &selection.to_string(), 303).await;
    assert!(reply.contains("location: /owner/collection\r\n"));

    // The three predicates together select Sample 00020, 00040, ... 10000.
    // Verify the exact IDs in that name order, not just the count or endpoints.
    for number in 1..=MATCH_COUNT.div_ceil(PAGE_SIZE) {
        let page = collection(&server, &cookie, number).await;
        assert_page(&page, number, MATCH_COUNT, MATCH_STEP);
    }

    // All Cedar purchases are on North, so only this negative control
    // distinguishes an applied location filter from an ignored one.
    selection["location"] = "South".into();
    server.filters(&headers, &selection.to_string(), 303).await;
    let empty = collection(&server, &cookie, 1).await;
    assert_page(&empty, 1, 0, 1);
    assert!(empty.contains(r#"<p role="status">No bottles on this page.</p>"#));
    assert!(empty.contains("Clear filters"));

    let reset = json!({"csrf": csrf, "clear": true}).to_string();
    let reply = server.filters(&headers, &reset, 303).await;
    assert!(reply.contains("location: /owner/collection\r\n"));
    let cleared = collection(&server, &cookie, 1).await;
    assert_page(&cleared, 1, BOTTLES, 1);
    for field in ["search", "location", "tag"] {
        assert!(
            rendered_filter(&cleared, field).is_empty(),
            "uncleared {field}"
        );
    }
    assert!(!cleared.contains("applied-filters"));
}

async fn collection(server: &Server, cookie: &str, page: u32) -> String {
    let route = if page == 1 {
        "GET /owner/collection".to_owned()
    } else {
        format!("GET /owner/collection/{page}")
    };
    server.send(&route, cookie, "", 200).await
}

fn assert_page(html: &str, number: u32, total: u32, step: u32) {
    assert!(html.contains(&format!(">Results · Page {number}</p>")));
    let offset = (number - 1) * PAGE_SIZE;
    let end = (offset + PAGE_SIZE).min(total);
    let expected: Vec<_> = (offset + 1..=end)
        .map(|n| id_for_name_rank(n * step))
        .collect();
    let ids: Vec<_> = html
        .split(r#"<p class="bottle-id">Bottle ID: "#)
        .skip(1)
        .map(|rest| {
            let (id, _) = rest.split_once("</p>").expect("bottle ID paragraph");
            u128::from_str_radix(id, 16).expect("hex bottle ID")
        })
        .collect();
    assert_eq!(
        ids, expected,
        "bottle IDs on page {number} of {total} matches"
    );
    for (rel, label, target) in [
        ("prev", "Previous page", (number > 1).then_some(number - 1)),
        ("next", "Next page", (end < total).then_some(number + 1)),
    ] {
        if let Some(target) = target {
            let link = format!(r#"<a rel="{rel}" href="/owner/collection/{target}">{label}</a>"#);
            assert!(html.contains(&link), "wrong {label} link on page {number}");
        } else {
            assert!(!html.contains(label), "unexpected {label} on page {number}");
        }
    }
}
