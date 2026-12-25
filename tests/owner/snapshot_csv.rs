//! F14 (#8): the North filter selects the same committed purchase in HTML and safe CSV.
use super::{Server, csrf_value};

fn check_page(page: &str, committed: bool) {
    assert!(page.contains(r#"<li class="filter-chip">Location: North</li>"#));
    assert_eq!(
        page.matches("data-bottle=\"").count(),
        if committed { 0 } else { 1 }
    );
    assert!(
        !page.contains(r#"<p class="bottle-id">Bottle ID: 02020202020202020202020202020202</p>"#)
    );
    assert!(!page.contains(">Location: South</p>"));
    if committed {
        assert!(page.contains("No bottles on this page."));
        assert!(!page.contains(r#"<p class="bottle-id">Bottle ID: "#));
    } else {
        assert!(page.contains("<h2>Cedar</h2>"));
        let (_, details) = page.split_once(r#"<div id="details-0">"#).unwrap();
        let (card, _) = details.split_once("</li>").unwrap();
        assert!(card.contains(">Sealed · 750 of 750 mL remaining (100%)</p>"));
        assert!(card.contains(concat!(
            "Bottle ID: …010101</summary>",
            r#"<p class="bottle-id">Bottle ID: 01010101010101010101010101010101</p>"#,
        )));
        assert!(card.contains(r#"</details><p id="location-0">Location: North</p></div>"#));
    }
}

fn check_csv(body: &str, committed: bool) {
    let mut reader = csv::Reader::from_reader(body.as_bytes());
    assert_eq!(
        reader.headers().unwrap().iter().collect::<Vec<_>>(),
        [
            "bottle_id",
            "release_id",
            "brand",
            "name",
            "type",
            "distillery",
            "country",
            "region",
            "age_years",
            "abv_percent",
            "batch",
            "capacity_ml",
            "remaining_ml",
            "status",
            "purchase_date",
            "cost_minor",
            "currency",
            "location",
            "tags",
            "notes",
        ]
    );
    let mut rows = reader.records();
    if !committed {
        let row = rows.next().expect("North purchase missing").unwrap();
        assert_eq!(
            [&row[0], &row[3], &row[11], &row[12], &row[13], &row[17]],
            [
                "01010101-0101-0101-0101-010101010101",
                "Cedar",
                "750",
                "750",
                "sealed",
                "North",
            ]
        );
    }
    assert!(rows.next().is_none(), "unexpected additional North CSV row");
}

/// Apply the North filter once per owner session, before comparing downloads.
pub(super) async fn apply_north(server: &Server, cookie: &str) {
    let page = server.send("GET /owner/collection", cookie, "", 200).await;
    // Only filter on location: neither the shared release nor the bottle status
    // should mask a leak of the South purchase into the North results.
    let filters = serde_json::json!({
        "csrf": csrf_value(&page), "search": "", "kind": "", "location": "North",
        "tag": "", "status": "", "sort": "name", "archived": false,
    });
    server
        .filters(
            &format!("{}{cookie}", server.origin()),
            &filters.to_string(),
            303,
        )
        .await;
}

/// Return the safe CSV body for the already applied North filter.
/// `committed` selects the state after the writer moves the purchase to South.
pub(super) async fn north(server: &Server, cookie: &str, committed: bool) -> String {
    let page = server.send("GET /owner/collection", cookie, "", 200).await;
    check_page(&page, committed);
    let csrf = csrf_value(&page);
    let (_, version) = page
        .split_once(r#"<fieldset id="csv" data-filter-version=""#)
        .unwrap();
    let (version, _) = version.split_once('"').unwrap();
    let reply = server
        .send(
            "GET /owner/export.csv",
            &format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: {version}\r\n"),
            "",
            200,
        )
        .await;
    let (head, body) = reply.split_once("\r\n\r\n").unwrap();
    let length = format!("content-length: {}", body.len());
    for field in [
        "content-type: text/csv; charset=utf-8",
        r#"content-disposition: attachment; filename="caskhead.csv""#,
        &length,
    ] {
        assert!(head.lines().any(|line| line == field));
    }
    check_csv(body, committed);
    body.to_owned()
}
