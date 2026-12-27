//! F02/N06: legacy HTML baseline for full loopback requests, not redesigned render time.
use super::{csrf_value, rendered_filter, scale_fixture};
use serde_json::json;
use std::time::{Duration, Instant};

#[tokio::test]
async fn list_and_search_ten_thousand_purchases() {
    super::legacy_ui!(list_and_search_ten_thousand_purchases);
    let measure = std::env::var("CASKHEAD_MEASURE_COLLECTION").as_deref() == Ok("1");
    // Always check behavior. Collect timings only on a dedicated run, not in parallel CI.
    let (warmups, samples) = if measure { (5, 100) } else { (0, 1) };
    let server = scale_fixture::seeded().await;
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let first = "GET /owner/collection";
    let initial = server.send(first, &cookie, "", 200).await;
    let csrf = csrf_value(&initial);
    let clear = json!({"csrf": csrf, "clear": true}).to_string();
    let search = json!({"csrf": csrf, "search": "Cedar", "kind": "", "location": "",
        "tag": "", "status": "", "sort": "name", "archived": false})
    .to_string();
    let mut lists = Vec::new();
    let mut searches = Vec::new();
    for i in 0..warmups + samples {
        server.filters(&headers, &clear, 303).await;
        let start = Instant::now();
        let page = server.send(first, &cookie, "", 200).await;
        let list_elapsed = start.elapsed();
        check_page(&page, "", 1);

        let start = Instant::now();
        let redirect = server.filters(&headers, &search, 303).await;
        let page = server.send(first, &cookie, "", 200).await;
        let search_elapsed = start.elapsed();
        assert!(redirect.contains("location: /owner/collection\r\n"));
        check_page(&page, "Cedar", 10);
        if measure && i >= warmups {
            lists.push(list_elapsed);
            searches.push(search_elapsed);
        }
    }
    if measure {
        let list = report("list", &mut lists);
        let search = report("search", &mut searches);
        let target = Duration::from_millis(500);
        assert!(list < target && search < target, "N06 p95 target missed");
    }
}

fn check_page(page: &str, search: &str, step: usize) {
    assert_eq!(rendered_filter(page, "search"), search);
    let names = page
        .split(r#"<li class="bottle-card"><div id="release-"#)
        .skip(1)
        .map(|card| {
            card.split_once("<h2>")
                .unwrap()
                .1
                .split_once("</h2>")
                .unwrap()
                .0
        });
    assert!(names.eq((1..=25).map(|n| format!("Sample {:05}", n * step))));
    assert!(page.contains("Next page"));
}

fn report(operation: &str, samples: &mut [Duration]) -> Duration {
    assert_eq!(samples.len(), 100);
    samples.sort_unstable();
    let p95 = samples[94]; // Nearest rank, one-based sample 95 of 100.
    println!("{operation} n=100 p95={p95:?} max={:?}", samples[99]);
    p95
}
