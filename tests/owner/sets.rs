use super::{Server, csrf_value, logout_during_owner_read};
use caskhead::{application::sets, domain::collectible_set::SetId};
use serde_json::json;

const INDEX: &str = "GET /owner/sets";
const SAVE: &str = "POST /owner/sets";
const ID: &str = "aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa";
const SET: SetId = SetId([
    0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0x4a, 0xaa, 0x8a, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa,
]);

#[tokio::test]
async fn confirmed_owner_links_only_the_reviewed_purchase_and_can_clear_an_archived_link() {
    let server = Server::start().await;
    let detail = format!("{INDEX}/{ID}");
    for route in [INDEX, &detail] {
        server.send(route, "", "", 401).await;
    }
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    assert!(account.contains("href=\"/owner/sets\""));
    let csrf = csrf_value(&account);
    let index = server.send(INDEX, &cookie, "", 200).await;
    assert!(index.contains(csrf) && index.contains("/owner/sets.js"));
    server.send(&detail, &cookie, "", 404).await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql("INSERT INTO release(id,name,notes) VALUES(zeroblob(16),'<b>Rye','secret-release-note');
        INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location) VALUES(zeroblob(16),zeroblob(16),700,0,'finished','<i>Shelf');")
        .execute(&pool).await.unwrap();
    let headers = format!("{}{cookie}", server.origin());
    let send = async |h: &str, data: String, status| {
        server
            .request(SAVE, h, "application/json", data, status)
            .await
    };
    let create = json!({"action":"create","csrf":csrf,"confirm":true,"set":ID,"name":"<i>Series","labels":["<b>One", "<b>One"]});
    send(&cookie, create.to_string(), 403).await;
    send(&server.origin(), create.to_string(), 401).await;
    server.send(SAVE, &headers, &create.to_string(), 415).await;
    for (key, value, status) in [
        ("confirm", json!(false), 422),
        ("csrf", json!("wrong"), 403),
        ("labels", json!([" "]), 422),
        ("revision", json!(null), 400),
    ] {
        let mut bad = create.clone();
        bad[key] = value;
        send(&headers, bad.to_string(), status).await;
    }
    server.send(&detail, &cookie, "", 404).await;
    send(&headers, create.to_string(), 201).await;
    send(&headers, create.to_string(), 409).await;
    let index = server.send(INDEX, &cookie, "", 200).await;
    assert!(index.contains(&format!("/owner/sets/{ID}")) && index.contains("&lt;i&gt;Series"));
    let empty = server.send(&detail, &cookie, "", 200).await;
    for label in [csrf, "&lt;b&gt;One", "&lt;b&gt;Rye", "&lt;i&gt;Shelf"] {
        assert!(empty.contains(label));
    }
    for secret in [
        "secret-release-note",
        "<b>Rye",
        "<i>Series",
        "<b>One",
        "<i>Shelf",
    ] {
        assert!(!empty.contains(secret));
    }
    let mut link = json!({"action":"link","csrf":csrf,"confirm":true,"set":ID,"revision":"1","position":1,"bottle":"00000000000000000000000000000000","bottle_revision":"1","release_revision":"1"});
    sqlx::query("UPDATE release SET name='Renamed',revision=2")
        .execute(&pool)
        .await
        .unwrap();
    send(&headers, link.to_string(), 409).await;
    assert_eq!(sets::load(&pool, SET).await.unwrap().revision, 1);
    link["release_revision"] = json!("2");
    send(&headers, link.to_string(), 204).await;
    send(&headers, link.to_string(), 409).await;
    let saved = sets::load(&pool, SET).await.unwrap();
    assert_eq!(
        (saved.revision, saved.active_count, saved.slot_count),
        (2, 1, 2)
    );
    assert!(
        server
            .send(&detail, &cookie, "", 200)
            .await
            .contains("Renamed")
    );
    sqlx::query("UPDATE bottle SET revision=2,archive_at=CURRENT_TIMESTAMP")
        .execute(&pool)
        .await
        .unwrap();
    let page = server.send(&detail, &cookie, "", 200).await;
    assert!(page.contains("Renamed") && page.to_lowercase().contains("archived"));
    let unlink =
        json!({"action":"unlink","csrf":csrf,"confirm":true,"set":ID,"revision":"2","position":1});
    send(&headers, unlink.to_string(), 204).await;
    send(&headers, unlink.to_string(), 409).await;
    let cleared = sets::load(&pool, SET).await.unwrap();
    assert_eq!((cleared.revision, cleared.active_count), (3, 0));
    assert!(cleared.slots.iter().all(|slot| slot.bottle_id.is_none()));
    assert!(
        !server
            .send(&detail, &cookie, "", 200)
            .await
            .contains("Renamed")
    );
}

#[tokio::test]
async fn logout_during_set_reads_withholds_private_results() {
    for route in [INDEX, &format!("{INDEX}/{ID}")] {
        let response = logout_during_owner_read(route, "").await;
        assert!(response.contains("Sign-in required") && !response.contains("/owner/sets.js"));
    }
}

#[tokio::test]
async fn maximal_escaped_set_fits_but_the_request_limit_is_enforced() {
    let server = Server::start().await;
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let headers = format!("{}{cookie}", server.origin());
    let text = "x".repeat(512);
    let create = json!({"action":"create","csrf":csrf_value(&account),"confirm":true,"set":ID,"name":text,"labels":vec![&text;128]});
    let body = create.to_string().replace(&text, &"\\u0078".repeat(512));
    assert!(body.len() > 396288);
    server
        .request(
            SAVE,
            &headers,
            "application/json",
            " ".repeat(400 * 1024 + 1),
            413,
        )
        .await;
    server
        .request(SAVE, &headers, "application/json", body, 201)
        .await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    let saved = sets::load(&pool, SET).await.unwrap();
    assert_eq!(saved.slots.len(), 128);
    assert!(saved.slots.iter().all(|slot| slot.label == text));
}
