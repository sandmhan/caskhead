use super::{Server, csrf_value, logout_during_owner_read};
use serde_json::json;

const INDEX: &str = "GET /owner/infinity";
const SAVE: &str = "POST /owner/infinity";
const ID: &str = "00112233445546778899aabbccddeeff";

#[tokio::test]
async fn only_a_confirmed_owner_can_debit_a_source_and_withdraw_from_the_blend() {
    let server = Server::start().await;
    let detail = format!("{INDEX}/{ID}");
    for route in [INDEX, &detail] {
        server.send(route, "", "", 401).await;
    }
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&account);
    assert!(account.contains("href=\"/owner/infinity\""));
    let index = server.send(INDEX, &cookie, "", 200).await;
    assert!(index.contains(csrf) && index.contains("/owner/infinity.js"));
    server.send(&detail, &cookie, "", 404).await;
    server
        .send(&format!("{detail}?page=1"), &cookie, "", 400)
        .await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name,abv_bp) VALUES (zeroblob(16),'<b>Rye',4800);
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
           SELECT id,id,700,50,'opened' FROM release;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let headers = format!("{}{cookie}", server.origin());
    let send = async |h: &str, data: String, status| {
        server
            .request(SAVE, h, "application/json", data, status)
            .await
    };
    let create = json!({"csrf":csrf,"confirm":true,"infinity":ID,"action":"create","name":"<i>House","capacity_ml":100});
    send(&cookie, create.to_string(), 403).await;
    send(&server.origin(), create.to_string(), 401).await;
    server.send(SAVE, &headers, &create.to_string(), 415).await;
    send(&headers, " ".repeat(8193), 413).await;
    for (key, value, status) in [
        ("confirm", json!(false), 422),
        ("csrf", json!("wrong"), 403),
        ("name", json!(" "), 422),
        ("revision", json!(null), 400),
    ] {
        let mut bad = create.clone();
        bad[key] = value;
        send(&headers, bad.to_string(), status).await;
    }
    server.send(&detail, &cookie, "", 404).await;
    assert!(
        send(&headers, create.to_string(), 201)
            .await
            .ends_with("\r\n\r\n")
    );
    send(&headers, create.to_string(), 409).await;
    let index = server.send(INDEX, &cookie, "", 200).await;
    assert!(index.contains(&format!("/owner/infinity/{ID}")) && index.contains("&lt;i&gt;House"));
    let empty = server.send(&detail, &cookie, "", 200).await;
    assert!(empty.contains(csrf) && empty.contains("&lt;b&gt;Rye") && !empty.contains("<b>Rye"));
    assert!(empty.contains("Not applicable (empty)") && empty.contains("No entries"));
    let add = json!({"csrf":csrf,"confirm":true,"infinity":ID,"action":"add","revision":"1","source":"00000000000000000000000000000000","bottle_revision":"1","release_revision":"1","volume_ml":30});
    for (key, value, status) in [
        ("release_revision", json!("2"), 409),
        ("bottle_revision", json!("2"), 409),
        ("volume_ml", json!(51), 422),
        ("abv_bp", json!(5000), 400),
    ] {
        let mut bad = add.clone();
        bad[key] = value;
        send(&headers, bad.to_string(), status).await;
    }
    assert!(
        send(&headers, add.to_string(), 204)
            .await
            .ends_with("\r\n\r\n")
    );
    send(&headers, add.to_string(), 409).await;
    let withdraw = json!({"csrf":csrf,"confirm":true,"infinity":ID,"action":"withdraw","revision":"2","volume_ml":10});
    let mut overdraw = withdraw.clone();
    overdraw["volume_ml"] = json!(31);
    send(&headers, overdraw.to_string(), 422).await;
    send(&headers, withdraw.to_string(), 204).await;
    send(&headers, withdraw.to_string(), 409).await;
    sqlx::query("UPDATE release SET name='New',revision=2,abv_bp=5200")
        .execute(&pool)
        .await
        .unwrap();
    let saved = server.send(&detail, &cookie, "", 200).await;
    assert!(saved.contains("&lt;b&gt;Rye") && !saved.contains("<b>Rye"));
    let (summary, rest) = saved.split_once("<h2>Change the blend</h2>").unwrap();
    let (editor, ledger) = rest.split_once("<h2>Ledger</h2>").unwrap();
    assert!(
        summary.contains("20 mL / 100 mL")
            && summary.contains("<dt>Weighted ABV</dt><dd>48.00%</dd>")
    );
    assert!(summary.contains("<dt>Revision</dt><dd>3</dd>"));
    assert!(editor.contains("New · 52.00% ABV") && editor.contains(csrf));
    assert!(
        ledger.contains("Withdrew</td><td>10 mL")
            && ledger.contains("Added &lt;b&gt;Rye · 48.00% ABV")
    );
    for historical in [summary, ledger] {
        for forbidden in ["New ·", "52.00%", "00000000000000000000000000000000", csrf] {
            assert!(!historical.contains(forbidden));
        }
    }
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT remaining_ml,revision,(SELECT count(*) FROM infinity_entry),(SELECT count(*) FROM bottle_history) FROM bottle",
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(counts, (20, 2, 2, 1));
}

#[tokio::test]
async fn concurrent_logout_hides_infinity_lists_and_details() {
    for route in [INDEX, &format!("{INDEX}/{ID}")] {
        let response = logout_during_owner_read(route, "").await;
        assert!(response.contains("Sign-in required") && !response.contains("Weighted ABV"));
    }
}

#[tokio::test]
async fn distinct_pages_keep_lookahead_private_and_replay_the_whole_blend() {
    let server = Server::start().await;
    let cookie = server.login().await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "WITH RECURSIVE seq(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM seq WHERE n<21)
         INSERT INTO infinity(id,name,capacity_ml,created_at)
         SELECT unhex(printf('%032x',n)),printf('House %02d',n),750,'2025-01-01' FROM seq;
         INSERT INTO release(id,name,abv_bp) SELECT id,replace(name,'House','Malt'),0 FROM infinity;
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status)
         SELECT id,id,700,100,'opened' FROM release;
         INSERT INTO release(id,name) VALUES(zeroblob(16),'Missing strength');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status) VALUES(zeroblob(16),zeroblob(16),700,10,'opened');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,archive_at,location)
         SELECT randomblob(16),id,700,100,'opened','2025-01-01','Archived cellar' FROM release;
         WITH RECURSIVE seq(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM seq WHERE n<21)
         INSERT INTO infinity_entry(infinity_id,position,volume_ml,bottle_id,source_name,abv_bp)
         SELECT unhex(printf('%032x',1)),n,1,unhex(printf('%032x',n)),printf('Past %02d',n),4000 FROM seq;
         UPDATE infinity SET revision=22 WHERE name='House 01';",
    ).execute(&pool).await.unwrap();
    let first = server.send(INDEX, &cookie, "", 200).await;
    assert!(
        first.contains("House 02")
            && !first.contains("House 01")
            && first.contains("/owner/infinity/page/2")
    );
    assert_eq!(first.matches("House ").count(), 20);
    assert!(first.contains("rel=\"next\" href=\"/owner/infinity/page/2\""));
    let next = server
        .send(&format!("{INDEX}/page/2"), &cookie, "", 200)
        .await;
    assert!(next.contains("House 01") && !next.contains("House 02"));
    assert_eq!(next.matches("House ").count(), 1);
    assert!(!next.contains("rel=\"next\""));
    let root = format!("{INDEX}/{:032x}", 1);
    let first = server.send(&root, &cookie, "", 200).await;
    for path in ["/1/1/2", "/1/2/1", "/2/1/1"] {
        assert!(first.contains(&format!("{root}{path}")[4..]));
    }
    assert_eq!(first.matches("Past 01").count(), 1);
    assert_eq!(first.matches("Past 21").count(), 1);
    assert!(first.contains("Malt 20") && !first.contains("Malt 21"));
    let next = server
        .send(&format!("{root}/2/2/2"), &cookie, "", 200)
        .await;
    assert!(next.contains("Malt 21") && !next.contains("Malt 20") && next.contains("0.00% ABV"));
    assert!(next.contains("Past 01") && next.contains("Past 21") && !next.contains("Past 02"));
    for page in [first, next] {
        assert!(page.contains("21 mL") && page.contains("40.00%"));
        assert!(!page.contains("Archived cellar") && !page.contains("Missing strength"));
    }
    let mixed = server
        .send(&format!("{root}/2/1/2"), &cookie, "", 200)
        .await;
    let (summary, ledger) = mixed.split_once("<h2>Ledger</h2>").unwrap();
    assert_eq!(summary.matches("Past ").count(), 1);
    assert!(summary.contains("Past 21"));
    assert_eq!(ledger.matches("Past ").count(), 20);
    assert!(!ledger.contains("Past 01"));
    assert!(ledger.contains(&format!("{root}/2/2/2")[4..]));
    for suffix in ["/3/1/1", "/1/3/1", "/1/1/3"] {
        server
            .send(&format!("{root}{suffix}"), &cookie, "", 404)
            .await;
    }
    server
        .send(&format!("{INDEX}/page/3"), &cookie, "", 404)
        .await;
    for suffix in ["/01/1/1", "/1/0/1", "/1/1/4294967296"] {
        server
            .send(&format!("{root}{suffix}"), &cookie, "", 400)
            .await;
    }
    server
        .send(&format!("{INDEX}/{}", ID.to_uppercase()), &cookie, "", 400)
        .await;
}
