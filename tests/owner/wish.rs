use super::{Server, csrf_value};
use serde_json::json;

const POST: &str = "POST /owner/wishlist";
const JSON: &str = "application/json";

#[tokio::test]
async fn release_changes_between_review_and_confirmation_do_not_retarget_a_wish() {
    super::legacy_ui!(release_changes_between_review_and_confirmation_do_not_retarget_a_wish);
    let server = Server::start().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,revision) VALUES(zeroblob(16),'First',9007199254740993);
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
         VALUES(zeroblob(16),zeroblob(16),700,700,'sealed');",
    )
    .execute(&pool)
    .await
    .unwrap();
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let release = "0".repeat(32);
    let prefix = format!(r#"data-wish="{release}" data-revision="9007199254740993" data-draft=""#);
    let draft = page
        .split_once(&prefix)
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let mut wish = json!({"csrf":csrf_value(&page), "confirm":true, "draft":draft,
        "release":release, "revision":"9007199254740993", "priority":"high", "links":[]});
    sqlx::query("UPDATE release SET name='Revised', revision=revision+1")
        .execute(&pool)
        .await
        .unwrap();
    server
        .request(POST, &headers, JSON, wish.to_string(), 409)
        .await;
    wish["revision"] = json!("9007199254740994");
    server
        .request(POST, &headers, JSON, wish.to_string(), 303)
        .await;
    sqlx::query("UPDATE release SET archive_at=CURRENT_TIMESTAMP, revision=revision+1")
        .execute(&pool)
        .await
        .unwrap();
    let retired = server.send("GET /owner/collection", &cookie, "", 200).await;
    assert_eq!(retired.matches("data-wish=").count(), 1);
    assert!(retired.contains(r#"data-wish="""#));
    wish["revision"] = json!("9007199254740995");
    wish["draft"] = json!("11112233445546778899aabbccddeeff");
    server
        .request(POST, &headers, JSON, wish.to_string(), 409)
        .await;
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT lower(hex(id)), lower(hex(release_id)) FROM wishlist")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(rows, [(draft.to_owned(), release)]);
    pool.close().await;
}

#[tokio::test]
async fn empty_collection_can_save_a_maximum_escaped_wish_but_not_replay_it() {
    super::legacy_ui!(empty_collection_can_save_a_maximum_escaped_wish_but_not_replay_it);
    let server = Server::start().await;
    let cookie = server.login().await;
    let headers = format!("{}{cookie}", server.origin());
    let page = server.send("GET /owner/collection", &cookie, "", 200).await;
    let draft = page
        .split_once(r#"data-wish="" data-draft=""#)
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let link = format!(
        "https://example.test/{}",
        "a".repeat(2048 - "https://example.test/".len())
    );
    let wish = json!({"csrf":csrf_value(&page), "confirm":true, "draft":draft,
        "name":"n".repeat(512), "rarity":"r".repeat(512), "notes":"j".repeat(16384),
        "priority":"normal", "target_minor":i64::MAX.to_string(), "currency":"USD", "date":"2024-02-29", "links":vec![&link;16]});
    // Valid JSON can encode a single ASCII byte using six bytes.
    let body = wish
        .to_string()
        .replace("aaaaaa", &r#"\u0061"#.repeat(6))
        .replace("jjjj", &r#"\u006a"#.repeat(4));
    assert!(body.len() > 280 * 1024);
    server
        .request(POST, &headers, JSON, " ".repeat(320 * 1024 + 1), 413)
        .await;
    server.request(POST, &headers, JSON, &body, 303).await;
    server.request(POST, &headers, JSON, &body, 409).await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    let summary: (i64,String,i64,i64,i64) = sqlx::query_as("SELECT target_minor,notes,(SELECT count(*) FROM wishlist_link WHERE link=?),(SELECT count(*) FROM release),(SELECT count(*) FROM bottle) FROM wishlist")
        .bind(link).fetch_one(&pool).await.unwrap();
    assert_eq!(summary, (i64::MAX, "j".repeat(16384), 16, 0, 0));
    pool.close().await;
}
