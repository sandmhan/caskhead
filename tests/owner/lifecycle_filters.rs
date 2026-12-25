//! F02/F14 (#7): applied filters select the same finished purchase in HTML and CSV.
use super::{Server, csrf_value, csv_body, csv_filter_version};
use serde_json::json;

const COLLECTION: &str = "GET /owner/collection";

/// With the drill's first purchase still sealed, check the finished second purchase
/// at revision 6 (archived) or 7 (restored). Return CSV with archived included.
pub(super) async fn finished_csv(
    server: &Server,
    cookie: &str,
    second: &str,
    archived: bool,
) -> String {
    let page = server.send(COLLECTION, cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let headers = format!("{}{cookie}", server.origin());

    let download = async |include_archived| {
        let filters = json!({
            "csrf": csrf, "search": "", "kind": "", "location": "Shelf A",
            "tag": "gift", "status": "finished", "sort": "name", "archived": include_archived,
        });
        let applied = server.filters(&headers, &filters.to_string(), 303).await;
        assert!(applied.contains("location: /owner/collection\r\n"));
        let selected = server.send(COLLECTION, cookie, "", 200).await;
        let visible = !archived || include_archived;
        assert_collection(&selected, second, archived, include_archived, visible);

        let version = csv_filter_version(&selected);
        let response = server
            .send(
                "GET /owner/export.csv",
                &format!(
                    "{cookie}X-Caskhead-Csrf: {}\r\nX-Caskhead-Filters: {version}\r\n",
                    csrf_value(&selected)
                ),
                "",
                200,
            )
            .await;
        let body = csv_body(&response, "caskhead.csv");
        assert_csv(body, second, visible);
        body.to_owned()
    };
    download(false).await;
    download(true).await
}

fn assert_collection(
    page: &str,
    second: &str,
    archived: bool,
    include_archived: bool,
    visible: bool,
) {
    for chip in ["Location: Shelf A", "Tag: gift", "Status: Finished"] {
        assert!(page.contains(&format!(r#"<li class="filter-chip">{chip}</li>"#)));
    }
    assert_eq!(
        page.contains(r#"<li class="filter-chip">Include archived bottles</li>"#),
        include_archived
    );
    let ids: Vec<_> = page
        .split(r#" data-bottle=""#)
        .skip(1)
        .map(|attribute| attribute.split_once('"').unwrap().0)
        .collect();
    let expected = visible.then_some(second);
    assert_eq!(ids, expected.as_slice());
    assert_eq!(page.contains("No bottles on this page."), !visible);
    if visible {
        let (revision, prefix) = if archived {
            (6, "Archived · ")
        } else {
            (7, "")
        };
        assert!(page.contains(&format!(
            r#" data-bottle="{second}" data-revision="{revision}" data-archived="{archived}""#
        )));
        assert!(page.contains(&format!(
            r#"<p id="volume-0">{prefix}Finished · 0 of 750 mL remaining (0%)</p>"#
        )));
        assert!(page.contains(&format!(r#"<p class="bottle-id">Bottle ID: {second}</p>"#)));
        assert!(page.contains(r#"<p id="location-0">Location: Shelf A</p>"#));
        if archived {
            assert!(!page.contains(&format!(r#" data-contents="{second}""#)));
        } else {
            assert!(page.contains(&format!(
                r#" data-contents="{second}" data-revision="{revision}" data-status="finished" data-capacity="750" data-remaining="0""#
            )));
        }
    }
}

fn assert_csv(body: &str, second: &str, visible: bool) {
    let mut csv = csv::Reader::from_reader(body.as_bytes());
    // Include archived changes membership, not the stable header (ADR 0009).
    assert_eq!(
        csv.headers().unwrap().iter().collect::<Vec<_>>(),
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
    let mut rows = csv.records();
    if visible {
        let row = rows
            .next()
            .expect("finished purchase missing from CSV")
            .unwrap();
        assert_eq!(row[0].replace('-', ""), second);
        assert_eq!(
            [
                &row[3], &row[11], &row[12], &row[13], &row[15], &row[16], &row[17], &row[18]
            ],
            [
                "Inventory drill rye",
                "750",
                "0",
                "finished",
                "5100",
                "USD",
                "Shelf A",
                r#"["gift"]"#
            ]
        );
    }
    assert!(rows.next().is_none(), "unexpected additional CSV row");
}
