//! N01 (#7): create the two synthetic purchases for the native owner HTTP drill.
use super::{Server, csrf_value};
use serde_json::{Value, json};

const COLLECTION: &str = "GET /owner/collection";
const CARD: &str = r#"<li class="bottle-card"><div id="release-"#;

/// Save North and South in an empty, signed-in collection, then edit North's release notes.
/// Return the compact bottle IDs in entry order.
pub(super) async fn enter(server: &Server, cookie: &str) -> (String, String) {
    let empty = server.send(COLLECTION, cookie, "", 200).await;
    assert!(empty.contains("No bottles on this page."));
    let write = format!("{}{cookie}", server.origin());
    let north = add(
        server,
        cookie,
        &write,
        "Synthetic North",
        "Shelf North",
        Some("1250"),
    )
    .await;
    let south = add(
        server,
        cookie,
        &write,
        "Synthetic South",
        "Shelf South",
        None,
    )
    .await;
    assert_ne!(north, south, "expected distinct purchases");

    let page = server.send(COLLECTION, cookie, "", 200).await;
    assert_eq!(page.matches(CARD).count(), 2, "expected two purchase cards");
    let target = release_target(purchase_card(&page, &north));
    let (release, revision) = target;
    assert_ne!(release, release_target(purchase_card(&page, &south)).0);

    let csrf = csrf_value(&page);
    let mut edit = get_release(server, cookie, csrf, target).await;
    assert_eq!(edit["name"], "Synthetic North");
    assert_eq!(edit["purchases"], "1");
    edit["notes"] = json!("Synthetic private memo");
    edit["csrf"] = json!(csrf);
    edit["release"] = json!(release);
    edit["revision"] = json!(revision);
    edit["confirm"] = json!(true);
    save(server, "POST /owner/release", &write, &edit).await;

    (north, south)
}

async fn add(
    server: &Server,
    cookie: &str,
    headers: &str,
    name: &str,
    location: &str,
    cost: Option<&str>,
) -> String {
    let form = server.send("GET /owner/new", cookie, "", 200).await;
    let draft = attribute(&form, r#"name="draft" value=""#);
    assert_eq!(draft.len(), 64, "expected release and bottle IDs");
    assert!(
        draft
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    );
    let mut entry = json!({
        "csrf": csrf_value(&form), "draft": draft, "confirm": true,
        "name": name, "brand": "", "capacity_ml": 700, "location": location
    });
    if let Some(cost) = cost {
        entry["cost_minor"] = json!(cost);
        entry["currency"] = json!("USD");
    }
    save(server, "POST /owner/new", headers, &entry).await;
    draft[32..].to_owned()
}

async fn save(server: &Server, route: &str, headers: &str, data: &Value) {
    let reply = server
        .request(route, headers, "application/json", data.to_string(), 303)
        .await;
    let (head, _) = reply.split_once("\r\n\r\n").unwrap();
    assert!(
        head.lines()
            .any(|line| line == "location: /owner/collection"),
        "{route} must redirect to the collection"
    );
}

fn purchase_card<'a>(page: &'a str, bottle: &str) -> &'a str {
    let selector = format!(r#" data-bottle="{bottle}""#);
    page.split(CARD)
        .skip(1)
        .map(|item| item.split_once("</li>").unwrap().0)
        .find(|card| card.contains(&selector))
        .expect("saved draft's bottle ID missing from collection")
}

fn release_target(card: &str) -> (&str, &str) {
    let release = attribute(card, r#" data-shared=""#);
    let revision = attribute(
        card,
        &format!(r#" data-shared="{release}" data-revision=""#),
    );
    (release, revision)
}

fn attribute<'a>(html: &'a str, marker: &str) -> &'a str {
    html.split_once(marker)
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
}

async fn get_release(
    server: &Server,
    cookie: &str,
    csrf: &str,
    (release, revision): (&str, &str),
) -> Value {
    let headers = format!(
        "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Release: {release}\r\nX-Caskhead-Revision: {revision}\r\n"
    );
    get_json(server, "GET /owner/release", &headers).await
}

async fn get_json(server: &Server, route: &str, headers: &str) -> Value {
    let reply = server.send(route, headers, "", 200).await;
    serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[tokio::test]
async fn confirmed_entries_keep_purchase_details_and_notes_separate() {
    super::legacy_ui!(confirmed_entries_keep_purchase_details_and_notes_separate);
    let server = Server::start().await;
    let cookie = server.login().await;
    let (north, south) = enter(&server, &cookie).await;

    let page = server.send(COLLECTION, &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    for (bottle, name, location, cost, currency, notes) in [
        (
            north,
            "Synthetic North",
            "Shelf North",
            "1250",
            "USD",
            "Synthetic private memo",
        ),
        (south, "Synthetic South", "Shelf South", "", "", ""),
    ] {
        let card = purchase_card(&page, &bottle);
        assert!(card.contains(&format!("<h2>{name}</h2>")));
        assert!(card.contains(">Sealed · 700 of 700 mL remaining (100%)</p>"));
        assert!(card.contains(&format!(">Location: {location}</p>")));
        let revision = attribute(
            card,
            &format!(r#" data-purchase="{bottle}" data-revision=""#),
        );
        let headers = format!(
            "{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Bottle: {bottle}\r\nX-Caskhead-Revision: {revision}\r\n"
        );
        let actual = get_json(&server, "GET /owner/acquisition", &headers).await;
        assert_eq!(actual["location"], location);
        assert_eq!(actual["cost_minor"], cost);
        assert_eq!(actual["currency"], currency);

        let release = get_release(&server, &cookie, csrf, release_target(card)).await;
        assert_eq!(release["name"], name);
        assert_eq!(release["purchases"], "1");
        assert_eq!(release["notes"], notes);
    }
}
