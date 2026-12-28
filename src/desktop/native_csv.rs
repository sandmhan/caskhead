//! Native router regression for per-window CSV scope and disconnect (#204, #8).
use super::*;

#[tokio::test]
async fn native_csv_scope_isolated_across_windows_and_disconnect() {
    legacy_ui!(native native_csv_scope_isolated_across_windows_and_disconnect);
    const FIRST: &str = "00000000-0000-0000-0000-000000000001";
    const PEER: &str = "00000000-0000-0000-0000-000000000002";
    const FRESH: &str = "00000000-0000-0000-0000-000000000003";
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release (id, name) VALUES (zeroblob(16), '=Synthetic rye');
         INSERT INTO bottle (id, release_id, capacity_ml, remaining_ml, status, location) VALUES
             (x'00000000000000000000000000000001', zeroblob(16), 700, 700, 'sealed', 'First shelf'),
             (x'00000000000000000000000000000002', zeroblob(16), 700, 700, 'sealed', 'Peer shelf'),
             (x'00000000000000000000000000000003', zeroblob(16), 700, 700, 'sealed', 'Fresh shelf');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let first_launch = DesktopAccess::new().unwrap();
    let peer_launch = DesktopAccess::new().unwrap();
    let first_cookie = format!("{COOKIE}={}", first_launch.credential());
    let peer_cookie = format!("{COOKIE}={}", peer_launch.credential());
    let first = TowerToHyperService::new(first_launch.router(8080, &pool).unwrap());
    let peer = TowerToHyperService::new(peer_launch.router(8080, &pool).unwrap());

    let initial = selection(&first, &first_cookie).await;
    apply_location(&first, &first_cookie, &initial.csrf, "First shelf").await;
    let stale = selection(&first, &first_cookie).await;
    let peer_initial = selection(&peer, &peer_cookie).await;
    apply_location(&peer, &peer_cookie, &peer_initial.csrf, "Peer shelf").await;
    let retained = selection(&peer, &peer_cookie).await;

    assert_csv(&first, &first_cookie, &stale, false, FIRST, "First shelf").await;
    assert_csv(&peer, &peer_cookie, &retained, false, PEER, "Peer shelf").await;

    apply_location(&first, &first_cookie, &stale.csrf, "Fresh shelf").await;
    for raw in [false, true] {
        let reply = first
            .call(stale.download(&first_cookie, raw))
            .await
            .unwrap();
        assert_refused(reply, StatusCode::CONFLICT).await;
    }
    let fresh = selection(&first, &first_cookie).await;
    assert_ne!(fresh.version, stale.version);
    // Request raw first, then omit consent: raw must not carry into the next request.
    for raw in [true, false] {
        assert_csv(&first, &first_cookie, &fresh, raw, FRESH, "Fresh shelf").await;
    }
    assert_csv(&peer, &peer_cookie, &retained, false, PEER, "Peer shelf").await;

    let disconnected = first
        .call(submit(
            "/owner/logout",
            ORIGIN,
            Some(&first_cookie),
            format!("csrf={}", fresh.csrf),
        ))
        .await
        .unwrap();
    assert_eq!(disconnected.status(), StatusCode::SEE_OTHER);
    assert_eq!(disconnected.headers()[header::LOCATION], DISCONNECTED_PATH);
    for raw in [false, true] {
        let reply = first
            .call(fresh.download(&first_cookie, raw))
            .await
            .unwrap();
        assert_refused(reply, StatusCode::UNAUTHORIZED).await;
    }
    // Use the peer's original controls without reloading or applying its filters again.
    assert_csv(&peer, &peer_cookie, &retained, false, PEER, "Peer shelf").await;
}

const BODY_LIMIT: usize = 64 * 1024;
type NativeService = TowerToHyperService<Router>;

struct Selection {
    csrf: String,
    version: String,
}

impl Selection {
    fn download(&self, cookie: &str, raw: bool) -> Request<Body> {
        let mut request = Request::get("/owner/export.csv")
            .header(header::HOST, HOST)
            .header(header::COOKIE, cookie)
            .header("x-caskhead-csrf", self.csrf.as_str())
            .header("x-caskhead-filters", self.version.as_str());
        if raw {
            request = request.header("x-caskhead-csv", "raw-confirmed");
        }
        request.body(Body::empty()).unwrap()
    }
}

async fn selection(service: &NativeService, cookie: &str) -> Selection {
    let page = service.call(read(COLLECTION, Some(cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), BODY_LIMIT).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    let value = |marker: &str| {
        html.split_once(marker)
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(value, _)| value.to_owned())
            .unwrap()
    };
    Selection {
        csrf: value(r#"name="csrf" value=""#),
        version: value(r#"<fieldset id="csv" data-filter-version=""#),
    }
}

async fn apply_location(service: &NativeService, cookie: &str, csrf: &str, location: &str) {
    let filters = serde_json::json!({
        "csrf": csrf, "search": "", "kind": "", "location": location, "tag": "",
        "status": "", "sort": "name", "archived": false
    });
    let reply = service
        .call(
            Request::post("/owner/filters")
                .header(header::HOST, HOST)
                .header(header::ORIGIN, ORIGIN)
                .header(header::COOKIE, cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(filters.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::SEE_OTHER, "apply {location}");
    assert_eq!(reply.headers()[header::LOCATION], COLLECTION);
}

async fn assert_csv(
    service: &NativeService,
    cookie: &str,
    selection: &Selection,
    raw: bool,
    id: &str,
    shelf: &str,
) {
    let reply = service.call(selection.download(cookie, raw)).await.unwrap();
    assert_eq!(reply.status(), StatusCode::OK, "export {shelf}, raw={raw}");
    assert_eq!(
        reply.headers()[header::CONTENT_TYPE],
        "text/csv; charset=utf-8"
    );
    assert_eq!(reply.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(reply.headers()["x-caskhead-csv-records"], "1");
    let (disposition, name) = if raw {
        (
            r#"attachment; filename="caskhead-raw.csv""#,
            "=Synthetic rye",
        )
    } else {
        (r#"attachment; filename="caskhead.csv""#, "'=Synthetic rye")
    };
    assert_eq!(reply.headers()[header::CONTENT_DISPOSITION], disposition);
    let body = to_bytes(reply.into_body(), BODY_LIMIT).await.unwrap();
    let mut reader = csv::Reader::from_reader(body.as_ref());
    let mut records = reader.records();
    let row = records.next().unwrap().unwrap();
    assert_eq!((&row[0], &row[3], &row[17]), (id, name, shelf));
    assert!(records.next().is_none(), "unexpected row for {shelf}");
}

async fn assert_refused(reply: Response, status: StatusCode) {
    assert_eq!(reply.status(), status);
    assert_eq!(reply.headers()[header::CACHE_CONTROL], "no-store");
    assert!(!reply.headers().contains_key(header::CONTENT_DISPOSITION));
    assert!(!reply.headers().contains_key("x-caskhead-csv-records"));
    let body = to_bytes(reply.into_body(), BODY_LIMIT).await.unwrap();
    let text = std::str::from_utf8(&body).unwrap();
    assert!(!text.contains("bottle_id,release_id") && !text.contains("=Synthetic rye"));
}
