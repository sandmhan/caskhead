//! Exercise the phone-only router over a private loopback server. No LAN bind.
use caskhead::{
    application::phone_credentials::PhoneSessions,
    web::{self, lan_address::LanAddress},
};
use std::sync::Arc;
use tokio::sync::{Mutex, oneshot};

#[path = "support/phone_http.rs"]
mod phone_http;
use phone_http::{HOST, ORIGIN, post};

#[tokio::test]
async fn only_a_matching_request_can_pair_and_revocation_stops_reuse() {
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let pin = sessions.lock().await.challenge().unwrap();
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router(address.clone(), sessions.clone());
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let path = "/pair/redeem";
    for private in [
        "/bottles",
        "/bottles/mapped",
        "/scan",
        "/scan/choices",
        "/pair/challenge",
        "/pair/revoke",
        "/owner/pair/challenge",
        "/owner/pair/revoke",
        "/owner/backup.zip",
    ] {
        post(addr, private, ORIGIN, b"", 404).await;
    }
    post(addr, path, "", pin.digits(), 403).await;
    post(
        addr,
        path,
        "Origin: http://other.invalid\r\n",
        pin.digits(),
        403,
    )
    .await;
    post(addr, path, &ORIGIN.repeat(2), pin.digits(), 403).await;
    post(
        addr,
        path,
        &format!("{ORIGIN}Host: {HOST}\r\n"),
        pin.digits(),
        403,
    )
    .await;
    post(addr, "/pair/redeem?pin=x", ORIGIN, pin.digits(), 400).await;
    for extra in ["Content-Type: text/plain", "Content-Encoding: gzip"] {
        post(
            addr,
            path,
            &format!("{ORIGIN}{extra}\r\n"),
            pin.digits(),
            415,
        )
        .await;
    }
    post(addr, path, ORIGIN, b"123456789", 413).await;
    let response = post(addr, path, ORIGIN, pin.digits(), 200).await;
    post(addr, path, ORIGIN, pin.digits(), 401).await;
    let (head, csrf) = response.split_once("\r\n\r\n").unwrap();
    let cookie = head
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .unwrap();
    let mut request = axum::http::Request::post("/bottles")
        .header("host", HOST)
        .header("origin", address.origin())
        .header("cookie", cookie.split_once(';').unwrap().0)
        .body(())
        .unwrap();
    let mut state = sessions.lock().await;
    assert!(!address.authorize_entry_write(request.headers(), &mut state));
    request
        .headers_mut()
        .insert("x-caskhead-csrf", csrf.parse().unwrap());
    assert!(address.authorize_entry_write(request.headers(), &mut state));
    state.revoke();
    assert!(!address.authorize_entry_write(request.headers(), &mut state));
    drop(state);
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn replacement_redemption_invalidates_previous_credentials_for_entry() {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router_with_entry(address, sessions.clone(), &pool);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));

    fn credentials(response: &str) -> (String, String) {
        let (head, csrf) = response.split_once("\r\n\r\n").unwrap();
        let cookie = head
            .lines()
            .find_map(|line| line.strip_prefix("set-cookie: "))
            .unwrap()
            .split_once(';')
            .unwrap()
            .0;
        (cookie.to_owned(), csrf.to_owned())
    }
    let pin = sessions.lock().await.challenge().unwrap();
    let first = post(addr, "/pair/redeem", ORIGIN, pin.digits(), 200).await;
    let (old_cookie, old_csrf) = credentials(&first);
    let replacement = sessions.lock().await.challenge().unwrap();
    let headers = |cookie: &str, csrf: &str| {
        format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n")
    };
    let old = headers(&old_cookie, &old_csrf);
    let before = br#"{"draft":"0000000000004000800000000000000100000000000040008000000000000002","confirm":true,"name":"Before replacement","brand":"Synthetic","capacity_ml":700,"location":"Shelf A"}"#;
    let after = br#"{"draft":"0000000000004000800000000000000300000000000040008000000000000004","confirm":true,"name":"After replacement","brand":"Synthetic","age_years":0,"abv_bp":4625,"capacity_ml":750,"location":"Shelf B"}"#;
    let save = async |headers: &str, body: &[u8], status| {
        phone_http::post_as(addr, "/bottles", headers, "application/json", body, status).await
    };
    // Issuing a replacement does not interrupt the existing phone.
    save(&old, before, 201).await;
    // Paired entry does not expose private owner views or their controls.
    for path in [
        "/owner/dashboard",
        "/owner/print/0",
        "/owner/print.css",
        "/owner/flights",
        "/owner/flights.js",
        "/owner/infinity",
        "/owner/infinity.js",
        "/owner/sets",
        "/owner/sets.js",
        "/owner/import",
        "/owner/import.js",
        "/owner/import/preview",
        "/owner/import/commit",
        "/owner/sets/page/2",
        "/owner/sets/00112233445546778899aabbccddeeff",
        "/owner/sets/00112233445546778899aabbccddeeff/page/2",
        "/owner/infinity/page/2",
        "/owner/infinity/00112233445546778899aabbccddeeff",
        "/owner/infinity/00112233445546778899aabbccddeeff/1/1/2",
        "/owner/flight-actions.js",
        "/owner/flights/00112233445546778899aabbccddeeff/results",
        "/owner/flights/00112233445546778899aabbccddeeff",
        "/owner/flights/00112233445546778899aabbccddeeff/sheet",
        "/owner/tastings",
        "/owner/tasting-history.js",
        "/owner/wishlist",
        "/owner/wish.js",
        "/owner/wishlist.js",
        "/owner/wishlist/convert",
        "/owner/convert.js",
    ] {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut socket = tokio::net::TcpStream::connect(addr).await.unwrap();
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {HOST}\r\n{old}X-Caskhead-Bottle: 00000000000040008000000000000002\r\nX-Caskhead-Revision: 1\r\nConnection: close\r\n\r\n"
        );
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 404 ") && response.ends_with("\r\n\r\n"));
    }
    for path in [
        "/owner/tastings",
        "/owner/flights",
        "/owner/flights/change",
        "/owner/infinity",
        "/owner/sets",
        "/owner/wishlist",
        "/owner/wishlist/convert",
    ] {
        phone_http::post_as(addr, path, &old, "application/json", b"{}", 404).await;
    }
    for path in ["/owner/import/preview", "/owner/import/commit"] {
        phone_http::post_as(addr, path, &old, "text/csv", b"name\r\nSample\r\n", 404).await;
    }
    let response = post(addr, "/pair/redeem", ORIGIN, replacement.digits(), 200).await;
    let (new_cookie, new_csrf) = credentials(&response);
    for denied in [
        old,
        headers(&old_cookie, &new_csrf),
        headers(&new_cookie, &old_csrf),
    ] {
        save(&denied, after, 403).await;
    }
    save(&headers(&new_cookie, &new_csrf), after, 201).await;

    type ReleaseRow = (String, String, Option<String>, Option<i64>, Option<i64>);
    let releases: Vec<ReleaseRow> =
        sqlx::query_as("SELECT hex(id), name, brand, age_years, abv_bp FROM release ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        releases,
        vec![
            (
                "00000000000040008000000000000001".into(),
                "Before replacement".into(),
                Some("Synthetic".into()),
                None,
                None,
            ),
            (
                "00000000000040008000000000000003".into(),
                "After replacement".into(),
                Some("Synthetic".into()),
                Some(0),
                Some(4625),
            ),
        ]
    );
    let bottles: Vec<(String, String, i64, i64, String, Option<String>)> = sqlx::query_as(
        "SELECT hex(id), hex(release_id), capacity_ml, remaining_ml, status, location FROM bottle ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        bottles,
        vec![
            (
                "00000000000040008000000000000002".into(),
                "00000000000040008000000000000001".into(),
                700,
                700,
                "sealed".into(),
                Some("Shelf A".into())
            ),
            (
                "00000000000040008000000000000004".into(),
                "00000000000040008000000000000003".into(),
                750,
                750,
                "sealed".into(),
                Some("Shelf B".into())
            ),
        ]
    );
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn manual_scan_and_entry_choices_are_protected_and_never_write() {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    sqlx::query(
        "INSERT INTO release (id, name) VALUES (X'00000000000000000000000000000001', 'Sample Rye')",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO barcode (gtin14, release_id, package_ml)
         VALUES ('00000000000116', X'00000000000000000000000000000001', 750)",
    )
    .execute(&pool)
    .await
    .unwrap();
    // Observe commits from the server's other connections, including updates
    // and deletes that would not change a table's row count.
    let mut observer = pool.acquire().await.unwrap();
    let version_before: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router_with_entry(address, sessions.clone(), &pool);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let pin = sessions.lock().await.challenge().unwrap();
    let response = post(addr, "/pair/redeem", ORIGIN, pin.digits(), 200).await;
    let (head, csrf) = response.split_once("\r\n\r\n").unwrap();
    let cookie = head
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .unwrap()
        .split_once(';')
        .unwrap()
        .0;
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    let scan = async |headers: &str, body: &[u8], status| {
        phone_http::post_as(addr, "/scan", headers, "application/json", body, status).await
    };
    for (body, expected) in [
        (
            br#"{"format":"UPC_E","digits":"00000116"}"#.as_slice(),
            "00000100000016",
        ),
        (
            br#"{"format":"EAN_8","digits":"00000116"}"#.as_slice(),
            "00000000000116",
        ),
        (
            br#"{"format":"UPC_A","digits":"012000003455"}"#.as_slice(),
            "00012000003455",
        ),
        (
            br#"{"format":"EAN_13","digits":"0012000003455"}"#.as_slice(),
            "00012000003455",
        ),
    ] {
        let response = scan(&auth, body, 200).await;
        let (head, actual) = response.split_once("\r\n\r\n").unwrap();
        assert_eq!(actual, expected);
        for header in [
            "content-type: text/plain; charset=utf-8",
            "cache-control: no-store",
            "referrer-policy: no-referrer",
            "x-content-type-options: nosniff",
            "default-src 'none'",
            "frame-ancestors 'none'",
        ] {
            assert!(head.contains(header), "missing {header}");
        }
        assert!(!head.contains("set-cookie:"));
        assert!(!head.contains("access-control-allow-origin:"));
    }
    let valid = br#"{"format":"EAN_8","digits":"00000116"}"#;
    let mut boundary = valid.to_vec();
    boundary.resize(256, b' ');
    let response = scan(&auth, &boundary, 200).await;
    assert_eq!(response.split_once("\r\n\r\n").unwrap().1, "00000000000116");
    boundary.push(b' ');
    scan(&auth, &boundary, 413).await;
    for invalid in [
        br#"{"format":"EAN_8","digits":"00000117"}"#.as_slice(),
        br#"{"format":"QR_CODE","digits":"00000116"}"#.as_slice(),
        br#"{"format":"EAN_8","digits":"123"}"#.as_slice(),
    ] {
        scan(&auth, invalid, 422).await;
    }
    for malformed in [
        b"[]".as_slice(),
        br#"{"format":"EAN_8"}"#.as_slice(),
        br#"{"format":"EAN_8","digits":116}"#.as_slice(),
        br#"{"format":"EAN_8","digits":"00000116","extra":true}"#.as_slice(),
        br#"{"format":"EAN_8","format":"UPC_E","digits":"00000116"}"#.as_slice(),
        b"{".as_slice(),
    ] {
        scan(&auth, malformed, 400).await;
    }
    phone_http::post_as(addr, "/scan", &auth, "text/plain", valid, 415).await;
    scan(&format!("{auth}Content-Encoding: gzip\r\n"), valid, 415).await;
    scan(ORIGIN, valid, 403).await;
    scan(&format!("{ORIGIN}Cookie: {cookie}\r\n"), valid, 403).await;
    scan(
        &format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: wrong\r\n"),
        valid,
        403,
    )
    .await;
    scan(
        &format!("Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n"),
        valid,
        403,
    )
    .await;
    scan(
        &format!("Origin: http://other.invalid\r\nCookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n"),
        valid,
        403,
    )
    .await;
    scan(&format!("{auth}Host: {HOST}\r\n"), valid, 403).await;
    phone_http::post_as(addr, "/scan?x=1", &auth, "application/json", valid, 400).await;

    let choices = async |headers: &str, body: &[u8], status| {
        phone_http::post_as(
            addr,
            "/scan/choices",
            headers,
            "application/json",
            body,
            status,
        )
        .await
    };
    choices(ORIGIN, valid, 403).await;
    for (body, expected) in [
        (
            valid.as_slice(),
            serde_json::json!({"gtin14": "00000000000116", "choices": [
                {"release": "00000000000000000000000000000001", "revision": "1",
                 "name": "Sample Rye", "brand": null, "package_ml": 750}
            ]}),
        ),
        (
            br#"{"format":"UPC_E","digits":"00000116"}"#.as_slice(),
            serde_json::json!({"gtin14": "00000100000016", "choices": []}),
        ),
    ] {
        let response = choices(&auth, body, 200).await;
        let (head, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(
            head.lines()
                .any(|line| line == "content-type: application/json")
        );
        assert!(head.lines().any(|line| line == "cache-control: no-store"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(body).unwrap(),
            expected
        );
    }

    sessions.lock().await.revoke();
    scan(&auth, valid, 403).await;
    choices(&auth, valid, 403).await;
    let version_after: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    assert_eq!(
        version_before, version_after,
        "scan committed a database write"
    );
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn scan_choices_are_private_ordered_and_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    // Insert in reverse order so ordering cannot be an insertion-order accident.
    for (id, name, brand, archived, revision) in [
        (
            [3_u8; 16],
            "Retired",
            Some("Hidden"),
            Some("2024-01-01"),
            1_i64,
        ),
        ([2_u8; 16], "Second", None, None, 42),
        ([1_u8; 16], "First", Some("Synthetic"), None, 7),
    ] {
        sqlx::query("INSERT INTO release (id, name, brand, notes, archive_at, revision) VALUES (?, ?, ?, 'private release notes', ?, ?)")
            .bind(id.as_slice()).bind(name).bind(brand).bind(archived).bind(revision)
            .execute(&pool).await.unwrap();
    }
    sqlx::query("INSERT INTO bottle (id, release_id, purchase_date, cost_minor, currency, capacity_ml, remaining_ml, status, location) VALUES (?, ?, '2024-01-01', 12345, 'USD', 700, 700, 'sealed', 'Private shelf')")
        .bind([4_u8; 16].as_slice()).bind([1_u8; 16].as_slice())
        .execute(&pool).await.unwrap();
    for (id, ml) in [
        ([3_u8; 16], 750_i64),
        ([2_u8; 16], 700),
        ([1_u8; 16], 750),
        ([1_u8; 16], 500),
    ] {
        sqlx::query(
            "INSERT INTO barcode (gtin14, release_id, package_ml) VALUES ('00012000003455', ?, ?)",
        )
        .bind(id.as_slice())
        .bind(ml)
        .execute(&pool)
        .await
        .unwrap();
    }

    // A separate connection sees commits from the server, including updates and deletes.
    let mut observer = pool.acquire().await.unwrap();
    let version_before: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router_with_entry(address, sessions.clone(), &pool);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let pin = sessions.lock().await.challenge().unwrap();
    let response = post(addr, "/pair/redeem", ORIGIN, pin.digits(), 200).await;
    let (head, csrf) = response.split_once("\r\n\r\n").unwrap();
    let cookie = head
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .unwrap()
        .split_once(';')
        .unwrap()
        .0;
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    let choices = async |headers: &str, body: &[u8], status| {
        phone_http::post_as(
            addr,
            "/scan/choices",
            headers,
            "application/json",
            body,
            status,
        )
        .await
    };
    let upc = br#"{"format":"UPC_A","digits":"012000003455"}"#;
    let ean = br#"{"format":"EAN_13","digits":"0012000003455"}"#;
    let expected = serde_json::json!({
        "gtin14": "00012000003455",
        "choices": [
            {"release": "01010101010101010101010101010101", "revision": "7", "name": "First", "brand": "Synthetic", "package_ml": 500},
            {"release": "01010101010101010101010101010101", "revision": "7", "name": "First", "brand": "Synthetic", "package_ml": 750},
            {"release": "02020202020202020202020202020202", "revision": "42", "name": "Second", "brand": null, "package_ml": 700}
        ]
    });
    for body in [upc.as_slice(), ean.as_slice()] {
        let response = choices(&auth, body, 200).await;
        let (head, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(head.contains("content-type: application/json"));
        assert!(head.contains("cache-control: no-store"));
        assert!(!head.contains("set-cookie:"));
        assert!(!head.contains("access-control-allow-origin:"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(body).unwrap(),
            expected
        );
    }
    let unknown = choices(&auth, br#"{"format":"EAN_8","digits":"00000116"}"#, 200).await;
    let (head, body) = unknown.split_once("\r\n\r\n").unwrap();
    assert!(head.contains("cache-control: no-store"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(body).unwrap(),
        serde_json::json!({"gtin14": "00000000000116", "choices": []})
    );
    let mut boundary = upc.to_vec();
    boundary.resize(256, b' ');
    choices(&auth, &boundary, 200).await;
    boundary.push(b' ');
    choices(&auth, &boundary, 413).await;
    choices(&auth, br#"{"format":"EAN_8","digits":"00000117"}"#, 422).await;
    choices(&auth, br#"{"format":"EAN_8"}"#, 400).await;
    choices(
        &auth,
        br#"{"format":"UPC_A","digits":"012000003455","extra":true}"#,
        400,
    )
    .await;
    phone_http::post_as(addr, "/scan/choices", &auth, "text/plain", upc, 415).await;
    choices(&format!("{auth}Content-Encoding: gzip\r\n"), upc, 415).await;
    phone_http::post_as(
        addr,
        "/scan/choices?x=1",
        &auth,
        "application/json",
        upc,
        400,
    )
    .await;
    choices(ORIGIN, upc, 403).await;
    choices(&format!("{ORIGIN}Cookie: {cookie}\r\n"), upc, 403).await;
    choices(
        &format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: wrong\r\n"),
        upc,
        403,
    )
    .await;
    choices(
        &format!("Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n"),
        upc,
        403,
    )
    .await;
    choices(
        &format!("Origin: http://other.invalid\r\nCookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n"),
        upc,
        403,
    )
    .await;
    sessions.lock().await.revoke();
    choices(&auth, upc, 403).await;
    let version_after: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    assert_eq!(
        version_before, version_after,
        "scan choices committed a database write"
    );
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn malformed_attempts_charge_the_socket_ip_even_across_challenges() {
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router(address, sessions.clone());
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let path = "/pair/redeem";
    for attempt in 1..=5 {
        sessions.lock().await.challenge().unwrap();
        let headers = format!("{ORIGIN}X-Forwarded-For: 192.0.2.{attempt}\r\n");
        if attempt == 1 {
            post(addr, path, &headers, b"123456789", 413).await;
        } else {
            post(addr, path, &headers, b"notapin!", 401).await;
        }
    }
    let pin = sessions.lock().await.challenge().unwrap();
    post(addr, path, ORIGIN, pin.digits(), 401).await;
    // Denial was the transport peer limit, not challenge consumption.
    let peer = "192.0.2.77".parse().unwrap();
    assert!(sessions.lock().await.redeem(peer, pin.digits()).is_some());
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
