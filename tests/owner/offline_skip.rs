//! N01/F14 (#7): reimport the filtered raw download into the same owner store.
use super::{Server, csrf_value, csv_body, csv_filter_version, rendered_filter};
use serde_json::{Value, json};

const COLLECTION: &str = "GET /owner/collection";
const EXPORT: &str = "GET /owner/export.csv";
const LOCATION: &str = "Shelf North";

/// Check the CSV part of offline drill step 4 after applying Shelf North and saving its photo.
pub(super) async fn check(server: &Server, cookie: &str, north: &str) {
    let before = server.send(COLLECTION, cookie, "", 200).await;
    assert_north_selected(&before, north);
    let version = csv_filter_version(&before);
    let [safe, raw] = downloads(server, cookie, &before).await;
    assert_north_csv(&safe, north);
    assert_north_csv(&raw, north);

    let import = server.send("GET /owner/import", cookie, "", 200).await;
    let csrf = import
        .split_once(r#"id="csv-import" data-csrf=""#)
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0;
    let headers = format!("{}{cookie}X-Caskhead-Csrf: {csrf}\r\n", server.origin());
    // Reuse the raw response payload verbatim for both requests, including its record separators.
    let bytes = raw.as_bytes();
    let preview = server
        .request(
            "POST /owner/import/preview",
            &headers,
            "text/csv",
            bytes,
            200,
        )
        .await;
    let preview = json_body(&preview);
    assert_eq!(preview["data_records"], 1);
    assert_eq!(
        preview["issues"],
        json!([{"record": 2, "kind": "existing_bottle"}])
    );
    let token = preview["token"]
        .as_str()
        .expect("duplicate-only preview grant");
    assert!(
        token.len() == 64
            && token
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    let confirm = format!(
        "{headers}X-Caskhead-Preview: {token}\r\nX-Caskhead-Duplicates: skip\r\nX-Caskhead-Confirm: import\r\n"
    );
    let committed = server
        .request(
            "POST /owner/import/commit",
            &confirm,
            "text/csv",
            bytes,
            200,
        )
        .await;
    assert_eq!(json_body(&committed), json!({"inserted": 0, "skipped": 1}));

    // Return without applying filters again: the previous selection and version must still work.
    let after = server.send(COLLECTION, cookie, "", 200).await;
    assert_north_selected(&after, north);
    assert_eq!(
        csv_filter_version(&after),
        version,
        "import changed the filter version"
    );
    let [safe_after, raw_after] = downloads(server, cookie, &after).await;
    assert_eq!(
        safe_after.as_bytes(),
        safe.as_bytes(),
        "safe CSV changed after skip"
    );
    assert_eq!(raw_after.as_bytes(), bytes, "raw CSV changed after skip");
}

fn assert_north_selected(page: &str, north: &str) {
    assert_eq!(rendered_filter(page, "location"), LOCATION);
    assert!(page.contains(r#"<li class="filter-chip">Location: Shelf North</li>"#));
    assert_eq!(
        page.matches(r#"<p class="bottle-id">Bottle ID: "#).count(),
        1
    );
    assert!(page.contains(&format!(r#"<p class="bottle-id">Bottle ID: {north}</p>"#)));
}

async fn downloads(server: &Server, cookie: &str, page: &str) -> [String; 2] {
    let csrf = csrf_value(page);
    let version = csv_filter_version(page);
    let headers = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: {version}\r\n");
    let safe = server.send(EXPORT, &headers, "", 200).await;
    let raw = server
        .send(
            EXPORT,
            &format!("{headers}X-Caskhead-Csv: raw-confirmed\r\n"),
            "",
            200,
        )
        .await;
    [
        csv_body(&safe, "caskhead.csv").to_owned(),
        csv_body(&raw, "caskhead-raw.csv").to_owned(),
    ]
}

fn assert_north_csv(body: &str, north: &str) {
    let mut csv = csv::Reader::from_reader(body.as_bytes());
    let columns = csv.headers().unwrap().clone();
    let mut rows = csv.records();
    let row = rows
        .next()
        .expect("North purchase missing from CSV")
        .unwrap();
    assert!(rows.next().is_none(), "unexpected additional CSV row");
    let cell = |column: &str| {
        let index = columns
            .iter()
            .position(|name| name == column)
            .unwrap_or_else(|| panic!("missing CSV column {column}"));
        &row[index]
    };
    // CSV uses hyphenated UUIDs; the owner collection identifies bottles in compact hex.
    assert_eq!(cell("bottle_id").replace('-', ""), north);
    for (column, expected) in [
        ("name", "Synthetic North"),
        ("cost_minor", "1250"),
        ("currency", "USD"),
        ("location", LOCATION),
        ("notes", "Synthetic private memo"),
    ] {
        assert_eq!(cell(column), expected, "North CSV {column}");
    }
}

fn json_body(response: &str) -> Value {
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(
        head.lines()
            .any(|line| line == "content-type: application/json")
    );
    serde_json::from_str(body).unwrap()
}
