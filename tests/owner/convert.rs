use super::{Server, csrf_value};
use serde_json::{Value, json};

const PATH: &str = "/owner/wishlist/convert";
const POST: &str = "POST /owner/wishlist/convert";
const JSON: &str = "application/json";
const NAMED: &str = "00000000000000000000000000000001";
const CATALOG: &str = "00000000000000000000000000000002";
const RELEASE: &str = "00000000000000000000000000000003";

fn conversion_draft(page: &str) -> &str {
    let draft = page
        .split_once(r#"<template id="convert-editor" data-draft=""#)
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    assert_eq!(draft.len(), 64);
    for id in [&draft[..32], &draft[32..]] {
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        assert_eq!(&id[12..13], "4");
        assert!(matches!(&id[16..17], "8" | "9" | "a" | "b"));
    }
    draft
}

fn named_purchase(page: &str) -> Value {
    json!({
        "csrf": csrf_value(page), "confirm": true, "wish": NAMED,
        "draft": conversion_draft(page), "release": null, "revision": null,
        "capacity_ml": 700, "location": "", "purchase_date": null,
        "cost_minor": null, "currency": null
    })
}

#[tokio::test]
async fn conversion_uses_owner_admission_and_bounded_json_even_on_an_empty_collection() {
    super::legacy_ui!(conversion_uses_owner_admission_and_bounded_json_even_on_an_empty_collection);
    let server = Server::start().await;
    let signed_out = server.send("GET /owner/collection", "", "", 401).await;
    assert!(!signed_out.contains("convert-editor"));
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert!(page.contains(r#"<script type="module" src="/owner/convert.js"></script>"#));
    let template = page
        .split_once("<template id=\"convert-editor\"")
        .unwrap()
        .1;
    assert!(
        template
            .split_once("</template>")
            .unwrap()
            .0
            .contains("<option>USD</option>")
    );
    let script = server.send("GET /owner/convert.js", "", "", 200).await;
    assert!(script.contains("content-type: text/javascript; charset=utf-8"));
    assert!(script.contains("caskhead:convert-wish"));
    assert!(!script.contains(csrf_value(&page)));
    assert!(!script.contains(conversion_draft(&page)));
    server.send(&format!("GET {PATH}"), &cookie, "", 405).await;
    let body = named_purchase(&page);
    server
        .request(POST, &server.origin(), JSON, body.to_string(), 401)
        .await;
    server
        .request(POST, &cookie, JSON, body.to_string(), 403)
        .await;
    server
        .request(POST, &headers, "text/plain", body.to_string(), 415)
        .await;
    server
        .request(POST, &headers, JSON, " ".repeat(8193), 413)
        .await;
    let mut bad_csrf = body.clone();
    bad_csrf["csrf"] = json!("not-the-token");
    server
        .request(POST, &headers, JSON, bad_csrf.to_string(), 403)
        .await;
    let mut unconfirmed = body.clone();
    unconfirmed["confirm"] = json!(false);
    server
        .request(POST, &headers, JSON, unconfirmed.to_string(), 422)
        .await;
    let mut injected = body.clone();
    injected["status"] = json!("opened");
    server
        .request(POST, &headers, JSON, injected.to_string(), 400)
        .await;
    server
        .request(POST, &headers, JSON, body.to_string(), 404)
        .await;
}

#[tokio::test]
async fn conversion_links_one_sealed_bottle_without_copying_wish_details_or_retargeting() {
    super::legacy_ui!(
        conversion_links_one_sealed_bottle_without_copying_wish_details_or_retargeting
    );
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,revision) VALUES(x'00000000000000000000000000000003','Catalog rye',9007199254740993);
         INSERT INTO wishlist(id,draft_name,priority,target_minor,currency,date,notes)
         VALUES(x'00000000000000000000000000000001','  <Rye>' || char(10) || '& Malt  ','high',1250,'USD','2024-01-02','Wish only');
         INSERT INTO wishlist(id,release_id,priority) VALUES(x'00000000000000000000000000000002',x'00000000000000000000000000000003','normal');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let named = named_purchase(&page);
    let response = server
        .request(POST, &headers, JSON, named.to_string(), 303)
        .await;
    assert!(response.contains("location: /owner/collection\r\n"));
    server
        .request(POST, &headers, JSON, named.to_string(), 409)
        .await;

    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let draft = &conversion_draft(&page)[32..];
    let mut catalog = json!({
        "csrf": csrf_value(&page), "confirm": true, "wish": CATALOG,
        "draft": draft, "release": RELEASE, "revision": "9007199254740993",
        "capacity_ml": 750, "location": " Shelf <2> ", "purchase_date": "2024-02-29",
        "cost_minor": "0", "currency": "JPY"
    });
    sqlx::query(
        "UPDATE release SET name='Revised rye', revision=revision+1 WHERE id=x'00000000000000000000000000000003'",
    )
    .execute(&pool)
    .await
    .unwrap();
    server
        .request(POST, &headers, JSON, catalog.to_string(), 409)
        .await;
    let bottle_count: i64 = sqlx::query_scalar("SELECT count(*) FROM bottle")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(bottle_count, 1);
    catalog["revision"] = json!("9007199254740994");
    server
        .request(POST, &headers, JSON, catalog.to_string(), 303)
        .await;
    // Replay with a different bottle UUID still conflicts on the wish link.
    catalog["draft"] = json!(&conversion_draft(&page)[..32]);
    server
        .request(POST, &headers, JSON, catalog.to_string(), 409)
        .await;

    type Purchase = (
        String,
        String,
        String,
        i64,
        i64,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
    );
    let purchases: Vec<Purchase> = sqlx::query_as(
        "SELECT lower(hex(w.wish_id)),r.name,b.status,b.capacity_ml,b.remaining_ml,b.purchase_date,b.cost_minor,b.currency,b.location
         FROM wishlist_conversion w JOIN bottle b ON b.id=w.bottle_id JOIN release r ON r.id=b.release_id
         ORDER BY w.wish_id",
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(
        purchases,
        [
            (
                NAMED.into(),
                "  <Rye>\n& Malt  ".into(),
                "sealed".into(),
                700,
                700,
                None,
                None,
                None,
                None
            ),
            (
                CATALOG.into(),
                "Revised rye".into(),
                "sealed".into(),
                750,
                750,
                Some("2024-02-29".into()),
                Some(0),
                Some("JPY".into()),
                Some(" Shelf <2> ".into())
            ),
        ]
    );
    let summary: (i64, i64, i64, String) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM bottle), target_minor, notes
         FROM wishlist WHERE id=x'00000000000000000000000000000001'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(summary, (2, 2, 1250, "Wish only".into()));
    pool.close().await;
}
