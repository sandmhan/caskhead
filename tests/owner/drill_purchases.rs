//! Partial #7 (F01, F04): two distinct sealed purchases of one owner-created release.
use super::{Server, csrf_value};
use serde_json::{Value, json};

const COLLECTION: &str = "GET /owner/collection";
const NAME: &str = "Inventory drill rye";
const LOCATION: &str = "Shelf A";
const CAPACITY_ML: u32 = 750;
const FIRST_COST: &str = "3400";
const SECOND_COST: &str = "5100";
const DRAFT: &str = r#"name="draft" value=""#;

/// Start with an empty, signed-in collection and return the IDs in save order.
pub(super) async fn enter(server: &Server, cookie: &str) -> (String, String) {
    let empty = server.send(COLLECTION, cookie, "", 200).await;
    assert!(empty.contains("No bottles on this page."));
    let headers = format!("{}{cookie}", server.origin());

    let form = server.send("GET /owner/new", cookie, "", 200).await;
    let draft = attribute(&form, DRAFT);
    assert_hex(draft, 64);
    let (release_draft, first) = draft.split_at(32);
    let entry = json!({
        "csrf": csrf_value(&form), "draft": draft, "confirm": true,
        "name": NAME, "brand": "", "capacity_ml": CAPACITY_ML, "location": LOCATION,
        "cost_minor": FIRST_COST, "currency": "USD"
    });
    save(server, &headers, &entry).await;

    let page = server.send(COLLECTION, cookie, "", 200).await;
    assert_eq!(page.matches(r#" data-bottle=""#).count(), 1);
    assert!(page.contains(&format!(r#" data-bottle="{first}""#)));
    let release = attribute(&page, r#" data-release=""#);
    assert_eq!(release, release_draft);
    let revision = attribute(
        &page,
        &format!(r#" data-release="{release}" data-revision=""#),
    );
    let another = page.split_once(r#"<template id="another">"#).unwrap().1;
    let second = attribute(another, DRAFT);
    assert_hex(second, 32);
    assert_ne!(first, second, "each purchase needs a distinct bottle ID");
    let entry = json!({
        "csrf": csrf_value(another), "draft": second, "confirm": true,
        "release": release, "revision": revision, "capacity_ml": CAPACITY_ML,
        "location": LOCATION, "cost_minor": SECOND_COST, "currency": "USD"
    });
    save(server, &headers, &entry).await;

    assert_purchases(server, cookie, release, revision, [first, second]).await;
    (first.to_owned(), second.to_owned())
}

async fn assert_purchases(
    server: &Server,
    cookie: &str,
    release: &str,
    revision: &str,
    ids: [&str; 2],
) {
    let page = server.send(COLLECTION, cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let cards: Vec<_> = page
        .split(r#"<li class="bottle-card"><div id="release-"#)
        .skip(1)
        .map(|item| item.split_once("</li>").unwrap().0)
        .collect();
    assert_eq!(cards.len(), 2, "expected exactly two purchase cards");
    let release_selector = format!(r#" data-release="{release}" data-revision="{revision}""#);

    for (id, cost) in ids.into_iter().zip([FIRST_COST, SECOND_COST]) {
        let selector = format!(r#" data-bottle="{id}" data-revision=""#);
        let card = cards
            .iter()
            .find(|card| card.contains(&selector))
            .expect("saved draft ID missing from collection");
        assert!(card.contains(&release_selector));
        assert!(card.contains(&format!("<h2>{NAME}</h2>")));
        assert!(card.contains(&format!(
            "Sealed · {CAPACITY_ML} of {CAPACITY_ML} mL remaining"
        )));
        let bottle_revision = attribute(card, &selector);
        let headers = format!(
            "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {id}\r\nX-Caskhead-Revision: {bottle_revision}\r\n"
        );
        let purchase = get_json(server, "GET /owner/acquisition", &headers).await;
        assert_eq!(purchase["location"], LOCATION);
        assert_eq!(purchase["currency"], "USD");
        assert_eq!(purchase["cost_minor"], cost);
    }

    let headers = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Release: {release}\r\nX-Caskhead-Revision: {revision}\r\n"
    );
    let shared = get_json(server, "GET /owner/release", &headers).await;
    assert_eq!(shared["purchases"], "2");
}

fn attribute<'a>(html: &'a str, marker: &str) -> &'a str {
    html.split_once(marker)
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
}

fn assert_hex(value: &str, len: usize) {
    assert_eq!(value.len(), len);
    assert!(value.bytes().all(|b| b.is_ascii_hexdigit()));
}

async fn save(server: &Server, headers: &str, entry: &Value) {
    let saved = server
        .request(
            "POST /owner/new",
            headers,
            "application/json",
            entry.to_string(),
            303,
        )
        .await;
    assert!(saved.contains("location: /owner/collection\r\n"));
}

async fn get_json(server: &Server, route: &str, headers: &str) -> Value {
    let reply = server.send(route, headers, "", 200).await;
    serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap()
}
