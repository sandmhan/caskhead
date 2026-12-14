//! Paired purchase of an exact, previously reviewed barcode choice.
#[path = "support/phone_http.rs"]
mod phone_http;

use std::{num::NonZeroU32, sync::Arc};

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
    let manual = r#"{"draft":"0000000000004000800000000000000100000000000040008000000000000003","confirm":true,"name":"Synthetic release","brand":"","capacity_ml":750,"location":"Shelf A"}"#;
    save(&auth, manual, 400).await;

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
