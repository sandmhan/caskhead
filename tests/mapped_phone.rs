//! Paired purchases of new releases and exact, previously reviewed barcode choices.
#[path = "support/phone_http.rs"]
mod phone_http;

use std::{net::SocketAddr, num::NonZeroU32, sync::Arc};

use caskhead::{
    application::{
        ReleaseChange, change_release, create_release, phone_credentials::PhoneSessions, release,
    },
    domain::{
        Barcode, ReleaseDetails, ReleaseId, Symbology,
        catalog_matches::{CatalogChoice, CatalogMapping, CatalogMatches},
    },
    storage::{
        self,
        barcodes::{lookup, save_mapping},
    },
    web::{self, lan_address::LanAddress},
};
use phone_http::{HOST, ORIGIN, post, post_as};
use tokio::sync::{Mutex, oneshot};

const RELEASE: ReleaseId = ReleaseId([1; 16]);
const OTHER: ReleaseId = ReleaseId([2; 16]);
const VALID: &str = r#"{"draft":"00000000000040008000000000000003","confirm":true,"release":"01010101010101010101010101010101","revision":"1","format":"EAN_13","digits":"0012000003455","package_ml":750,"location":"Shelf A"}"#;
const MANUAL: &str = r#"{"draft":"0000000000004000800000000000000100000000000040008000000000000003","confirm":true,"name":"Synthetic release","brand":"","capacity_ml":750,"location":"Shelf A"}"#;

async fn redeem(addr: SocketAddr, sessions: &Mutex<PhoneSessions>) -> (String, String) {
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
    (cookie.into(), csrf.into())
}

#[tokio::test]
async fn paired_mapped_purchase_requires_the_exact_live_reviewed_choice() {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let product = create_release(
        &pool,
        RELEASE,
        &ReleaseDetails {
            name: "Synthetic release".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    create_release(
        &pool,
        OTHER,
        &ReleaseDetails {
            name: "Other release".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let barcode = Barcode::new(Symbology::UpcE, "01234505").unwrap();
    let choice = CatalogChoice {
        release_id: RELEASE,
        package_ml: NonZeroU32::new(750).unwrap(),
    };
    save_mapping(
        &pool,
        &CatalogMapping {
            barcode: barcode.clone(),
            choice,
        },
    )
    .await
    .unwrap();
    let mappings_before = lookup(&pool, &barcode).await.unwrap().matches;
    assert_eq!(mappings_before, CatalogMatches::Single(choice));
    let rows_before: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT gtin14, hex(release_id), package_ml FROM barcode ORDER BY gtin14, release_id, package_ml",
    ).fetch_all(&pool).await.unwrap();

    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let router = web::phone_router_with_entry(
        LanAddress::parse("192.168.1.10", 8080).unwrap(),
        sessions.clone(),
        &pool,
    );
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let (cookie, csrf) = redeem(addr, &sessions).await;
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    let save = async |headers: &str, body: &str, status| {
        post_as(
            addr,
            "/bottles/mapped",
            headers,
            "application/json",
            body.as_bytes(),
            status,
        )
        .await
    };

    // Controls are checked before parsing. No credential belongs in a URL.
    save(ORIGIN, "{", 403).await;
    save(&format!("{ORIGIN}Cookie: {cookie}\r\n"), VALID, 403).await;
    save(
        &format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: wrong\r\n"),
        VALID,
        403,
    )
    .await;
    save(
        &format!("Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n"),
        VALID,
        403,
    )
    .await;
    save(
        &format!("Origin: http://other.invalid\r\nCookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n"),
        VALID,
        403,
    )
    .await;
    save(&format!("{auth}Host: {HOST}\r\n"), VALID, 403).await;
    post_as(
        addr,
        "/bottles/mapped?x=1",
        &auth,
        "application/json",
        VALID.as_bytes(),
        400,
    )
    .await;
    post_as(
        addr,
        "/bottles/mapped",
        &auth,
        "text/plain",
        VALID.as_bytes(),
        415,
    )
    .await;
    save(&format!("{auth}Content-Encoding: gzip\r\n"), VALID, 415).await;

    // The two purchase endpoints must not accept each other's drafts.
    post_as(
        addr,
        "/bottles",
        &auth,
        "application/json",
        VALID.as_bytes(),
        400,
    )
    .await;
    save(&auth, MANUAL, 400).await;

    for body in [
        "[]".to_owned(),
        "{".to_owned(),
        VALID.replace(",\"location\":\"Shelf A\"", ""),
        VALID.replace("\"confirm\":true", "\"confirm\":true,\"confirm\":true"),
        VALID.replace("\"confirm\":true", "\"confirm\":true,\"extra\":1"),
        VALID.replace("\"package_ml\":750", "\"package_ml\":\"750\""),
    ] {
        save(&auth, &body, 400).await;
    }
    for body in [
        VALID.replace("\"confirm\":true", "\"confirm\":false"),
        VALID.replace(
            "00000000000040008000000000000003",
            "00000000000000008000000000000003",
        ),
        VALID.replace(
            "01010101010101010101010101010101",
            "0101010101010101010101010101010A",
        ),
        VALID.replace("\"revision\":\"1\"", "\"revision\":\"01\""),
        VALID.replace("\"revision\":\"1\"", "\"revision\":\"0\""),
        VALID.replace("\"revision\":\"1\"", "\"revision\":\"9223372036854775808\""),
        VALID.replace("EAN_13", "QR_CODE"),
        VALID.replace("0012000003455", "0012000003456"),
        VALID.replace("\"package_ml\":750", "\"package_ml\":0"),
        VALID.replace("\"package_ml\":750", "\"package_ml\":4294967296"),
        VALID.replace("Shelf A", "Shelf\\nA"),
    ] {
        save(&auth, &body, 422).await;
    }
    for body in [
        VALID.replace("\"package_ml\":750", "\"package_ml\":700"),
        VALID.replace(
            "01010101010101010101010101010101",
            "02020202020202020202020202020202",
        ),
        VALID.replace(
            "01010101010101010101010101010101",
            "03030303030303030303030303030303",
        ),
        VALID.replace("\"revision\":\"1\"", "\"revision\":\"2\""),
        VALID.replace(
            "EAN_13\",\"digits\":\"0012000003455",
            "EAN_8\",\"digits\":\"00000116",
        ),
    ] {
        save(&auth, &body, 409).await;
    }
    let oversized = format!("{VALID}{}", " ".repeat(12 * 1024));
    save(&auth, &oversized, 413).await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);

    // EAN-13 and the stored UPC-E normalize to the same GTIN, but the selected
    // release and package must both match. This release ID is not UUIDv4.
    let boundary = format!("{VALID}{}", " ".repeat(12 * 1024 - VALID.len()));
    save(&auth, &boundary, 201).await;
    save(&auth, VALID, 409).await;
    let bottles: Vec<(String, String, i64, i64, String, Option<String>)> = sqlx::query_as(
        "SELECT hex(id), hex(release_id), capacity_ml, remaining_ml, status, location FROM bottle ORDER BY id"
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(
        bottles,
        vec![(
            "00000000000040008000000000000003".into(),
            "01010101010101010101010101010101".into(),
            750,
            750,
            "sealed".into(),
            Some("Shelf A".into())
        )]
    );
    assert_eq!(release(&pool, RELEASE).await.unwrap(), product);
    assert_eq!(
        lookup(&pool, &barcode).await.unwrap().matches,
        mappings_before
    );

    let retired = change_release(&pool, RELEASE, product.revision, ReleaseChange::Archive)
        .await
        .unwrap();
    let next_draft = VALID.replace(
        "00000000000040008000000000000003",
        "00000000000040008000000000000004",
    );
    save(
        &auth,
        &next_draft.replace(
            "\"revision\":\"1\"",
            &format!("\"revision\":\"{}\"", retired.revision),
        ),
        409,
    )
    .await;
    let restored = change_release(&pool, RELEASE, retired.revision, ReleaseChange::Restore)
        .await
        .unwrap();
    save(&auth, &next_draft, 409).await;
    assert_eq!(release(&pool, RELEASE).await.unwrap(), restored);
    assert_eq!(
        lookup(&pool, &barcode).await.unwrap().matches,
        mappings_before
    );
    let rows_after: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT gtin14, hex(release_id), package_ml FROM barcode ORDER BY gtin14, release_id, package_ml",
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(rows_after, rows_before);
    sessions.lock().await.revoke();
    save(
        &auth,
        &next_draft.replace(
            "\"revision\":\"1\"",
            &format!("\"revision\":\"{}\"", restored.revision),
        ),
        403,
    )
    .await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn manual_phone_purchase_price() {
    exercise_phone_purchase_price(false).await;
}

#[tokio::test]
async fn mapped_phone_purchase_price() {
    exercise_phone_purchase_price(true).await;
}

fn with_fields(body: &str, fields: &str) -> String {
    format!("{}{fields}}}", body.strip_suffix('}').unwrap())
}

async fn exercise_phone_purchase_price(mapped: bool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let (path, base) = if mapped {
        sqlx::query("INSERT INTO release (id, name) VALUES (?, 'Reviewed')")
            .bind(RELEASE.0)
            .execute(&pool)
            .await
            .unwrap();
        save_mapping(
            &pool,
            &CatalogMapping {
                barcode: Barcode::new(Symbology::Ean13, "0012000003455").unwrap(),
                choice: CatalogChoice {
                    release_id: RELEASE,
                    package_ml: NonZeroU32::new(750).unwrap(),
                },
            },
        )
        .await
        .unwrap();
        ("/bottles/mapped", VALID)
    } else {
        ("/bottles", MANUAL)
    };

    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let router = web::phone_router_with_entry(
        LanAddress::parse("192.168.1.10", 8080).unwrap(),
        sessions.clone(),
        &pool,
    );
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let (cookie, csrf) = redeem(addr, &sessions).await;
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    let submit = async |headers: &str, body: &str, status| {
        let response = post_as(
            addr,
            path,
            headers,
            "application/json",
            body.as_bytes(),
            status,
        )
        .await;
        let (head, data) = response.split_once("\r\n\r\n").unwrap();
        assert!(data.is_empty());
        for private in [
            "cost_minor",
            "currency",
            "9007199254740993",
            "9223372036854775807",
            "JPY",
            "KWD",
            "USD",
            "Shelf A",
        ] {
            assert!(!head.contains(private));
        }
    };

    let priced = with_fields(
        base,
        r#", "cost_minor":"9007199254740993", "currency":"JPY""#,
    );
    submit(ORIGIN, &priced, 403).await;
    // All rejected drafts use the same unused IDs as the first success below.
    for fields in [
        r#", "cost_minor":"0""#,
        r#", "currency":"USD""#,
        r#", "cost_minor":null, "currency":"USD""#,
        r#", "cost_minor":"0", "currency":null"#,
        r#", "cost_minor":"", "currency":"""#,
    ] {
        submit(&auth, &with_fields(base, fields), 422).await;
    }
    for amount in [
        "",
        "00",
        "+1",
        "-0",
        "-1",
        " 1",
        "1 ",
        "1.0",
        "1e0",
        "١",
        "9223372036854775808",
    ] {
        let fields = format!(r#", "cost_minor":"{amount}", "currency":"USD""#);
        submit(&auth, &with_fields(base, &fields), 422).await;
    }
    for currency in ["", "usd", "USD ", "XXX", "ZZZ"] {
        let fields = format!(r#", "cost_minor":"1", "currency":"{currency}""#);
        submit(&auth, &with_fields(base, &fields), 422).await;
    }
    for (field, value, other, other_value) in [
        ("cost_minor", "0", "currency", "USD"),
        ("currency", "USD", "cost_minor", "0"),
    ] {
        for wrong in ["0", "false", "[]", "{}"] {
            let fields = format!(r#", "{field}":{wrong}, "{other}":"{other_value}""#);
            submit(&auth, &with_fields(base, &fields), 400).await;
        }
        for duplicate in [
            format!(r#"null, "{field}":"{value}""#),
            format!(r#""{value}", "{field}":null"#),
        ] {
            let fields = format!(r#", "{field}":{duplicate}, "{other}":"{other_value}""#);
            submit(&auth, &with_fields(base, &fields), 400).await;
        }
    }
    let unconfirmed = priced.replace("\"confirm\":true", "\"confirm\":false");
    submit(&auth, &unconfirmed, 422).await;
    let unknown = with_fields(&priced, r#", "purchaseDate":"2026-01-01""#);
    submit(&auth, &unknown, 400).await;
    let invalid = with_fields(&priced, r#", "purchase_date":"2026-02-29""#);
    submit(&auth, &invalid, 422).await;
    let no_writes: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM barcode),
                (SELECT count(*) FROM bottle), (SELECT count(*) FROM bottle_history)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(no_writes, (i64::from(mapped), i64::from(mapped), 0, 0));

    let dated = with_fields(&priced, r#", "purchase_date":"2026-01-01""#);
    submit(&auth, &dated, 201).await;
    let zero = r#", "cost_minor":"0", "currency":"USD""#;
    submit(&auth, &with_fields(base, zero), 409).await;
    let mut expected = vec![(
        Some(9_007_199_254_740_993),
        Some("JPY".into()),
        Some("2026-01-01".into()),
    )];
    for (i, (fields, cost, currency)) in [
        (zero, Some(0), Some("USD")),
        (
            r#", "cost_minor":"9223372036854775807", "currency":"KWD""#,
            Some(i64::MAX),
            Some("KWD"),
        ),
        ("", None, None),
        (r#", "cost_minor":null, "currency":null"#, None, None),
        (r#", "cost_minor":null"#, None, None),
        (r#", "currency":null"#, None, None),
    ]
    .into_iter()
    .enumerate()
    {
        // Give each purchase distinct UUIDv4s while keeping the reviewed mapping unchanged.
        let base = base
            .replace(
                "00000000000040008000000000000003",
                &format!("000000000000400080000000000000{:02x}", i + 4),
            )
            .replace(
                "00000000000040008000000000000001",
                &format!("000000000000400080000000000000{:02x}", i + 20),
            );
        submit(&auth, &with_fields(&base, fields), 201).await;
        expected.push((cost, currency.map(str::to_owned), None));
    }
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    pool.close().await;

    let reopened = storage::open(dir.path()).await.unwrap();
    let prices: Vec<(Option<i64>, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT cost_minor, currency, purchase_date FROM bottle ORDER BY id")
            .fetch_all(&reopened)
            .await
            .unwrap();
    assert_eq!(prices, expected);
    reopened.close().await;
}

#[tokio::test]
async fn paired_manual_purchase_date_contract() {
    assert_purchase_date_contract(false).await;
}

#[tokio::test]
async fn paired_mapped_purchase_date_contract() {
    assert_purchase_date_contract(true).await;
}

async fn assert_purchase_date_contract(mapped: bool) {
    let dir = tempfile::tempdir().unwrap();
    let pool = storage::open(dir.path()).await.unwrap();
    let (path, sample) = if mapped {
        create_release(
            &pool,
            RELEASE,
            &ReleaseDetails {
                name: "Synthetic release".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        save_mapping(
            &pool,
            &CatalogMapping {
                barcode: Barcode::new(Symbology::Ean13, "0012000003455").unwrap(),
                choice: CatalogChoice {
                    release_id: RELEASE,
                    package_ml: NonZeroU32::new(750).unwrap(),
                },
            },
        )
        .await
        .unwrap();
        ("/bottles/mapped", VALID)
    } else {
        ("/bottles", MANUAL)
    };
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let router = web::phone_router_with_entry(
        LanAddress::parse("192.168.1.10", 8080).unwrap(),
        sessions.clone(),
        &pool,
    );
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let (cookie, csrf) = redeem(addr, &sessions).await;
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    let template: serde_json::Value = serde_json::from_str(sample).unwrap();
    let submit = async |slot: u8, fields: &str, status| {
        let id = format!("000000000000400080000000000000{slot:02x}");
        let draft = if mapped {
            id
        } else {
            format!("000000000000400090000000000000{slot:02x}{id}")
        };
        // Append raw fields so duplicate keys are sent rather than normalized.
        let mut request = template.clone();
        request["draft"] = draft.into();
        let body = request.to_string();
        let body = format!("{}{fields}}}", body.strip_suffix('}').unwrap());
        post_as(
            addr,
            path,
            &auth,
            "application/json",
            body.as_bytes(),
            status,
        )
        .await;
    };
    let dates = async || -> Vec<Option<String>> {
        sqlx::query_scalar("SELECT purchase_date FROM bottle ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap()
    };

    submit(1, r#", "purchase_date":"2024-02-29""#, 201).await;
    submit(1, r#", "purchase_date":"2020-02-29""#, 409).await;
    for value in [
        r#""""#,
        r#""2023-02-29""#,
        r#""2024-2-29""#,
        r#""2024-02-29T00:00:00Z""#,
    ] {
        submit(2, &format!(r#", "purchase_date":{value}"#), 422).await;
    }
    for value in ["20240229", "true", "[]", "{}"] {
        submit(2, &format!(r#", "purchase_date":{value}"#), 400).await;
    }
    for fields in [
        r#", "purchaseDate":"2024-02-29""#,
        r#", "purchase_date":null, "purchase_date":"2024-02-29""#,
        r#", "purchase_date":"2024-02-29", "purchase_date":null"#,
    ] {
        submit(2, fields, 400).await;
    }
    assert_eq!(dates().await, vec![Some("2024-02-29".into())]);
    let releases: i64 = sqlx::query_scalar("SELECT count(*) FROM release")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(releases, 1);

    submit(2, "", 201).await;
    submit(3, r#", "purchase_date":null"#, 201).await;
    assert_eq!(dates().await, vec![Some("2024-02-29".into()), None, None]);
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
