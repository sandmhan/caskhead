use super::{Server, csrf_value, logout_during_owner_read};
use serde_json::json;

const SETUP: &str = "GET /owner/flights";
const SAVE: &str = "POST /owner/flights";
const A: &str = "00112233445546778899aabbccddeeff";
const B: &str = "22222222222242228222222222222222";

#[tokio::test]
async fn host_draws_once_and_disjoint_bottles_produce_identical_anonymous_sheets() {
    let server = Server::start().await;
    let host = |id: &str| format!("GET /owner/flights/{id}");
    let sheet = |id: &str| format!("{}/sheet", host(id));
    for route in [SETUP, &host(A), &sheet(A)] {
        server.send(route, "", "", 401).await;
    }
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&account);
    let setup = server.send(SETUP, &cookie, "", 200).await;
    assert!(setup.contains(csrf) && setup.contains("/owner/flights.js"));
    server.send(&sheet(A), &cookie, "", 404).await;
    server.send(&host(A), &cookie, "", 404).await;
    server
        .send(&format!("{}?show=true", sheet(A)), &cookie, "", 400)
        .await;
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES (zeroblob(16),'<b>North rye'), (unhex(printf('%032x',1)),'South malt');
         WITH purchases(n,r,location) AS (VALUES(1,0,'<Top>'),(2,0,'<Top>'),(3,1,'Bottom'),(4,1,'Bottom'))
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location)
           SELECT unhex(printf('%032x',n)),unhex(printf('%032x',r)),700,n,'opened',location FROM purchases;",
    ).execute(&pool).await.unwrap();
    let headers = format!("{}{cookie}", server.origin());
    let body = |id: &str, location: &str| json!({"csrf":csrf,"draft":id,"count":2,"confirm":true,"search":"","location":location});
    let draft = body(A, "<Top>");
    let send = async |h: &str, data: String, status| {
        server
            .request(SAVE, h, "application/json", data, status)
            .await
    };
    send(&cookie, draft.to_string(), 403).await;
    send(&server.origin(), draft.to_string(), 401).await;
    server.send(SAVE, &headers, &draft.to_string(), 415).await;
    send(&headers, " ".repeat(16385), 413).await;
    for (key, value, status) in [
        ("confirm", json!(false), 422),
        ("csrf", json!("wrong"), 403),
        ("location", json!("Absent"), 422),
        ("expose", json!(true), 400),
    ] {
        let mut invalid = draft.clone();
        invalid[key] = value;
        send(&headers, invalid.to_string(), status).await;
    }
    let mut sheets = vec![];
    for (id, location, name, first) in [
        (A, "<Top>", "&lt;b&gt;North rye", 1),
        (B, "Bottom", "South malt", 3),
    ] {
        let data = body(id, location).to_string();
        let saved = send(&headers, data.clone(), 201).await;
        assert!(saved.ends_with("\r\n\r\n"));
        send(&headers, data, 409).await;
        let private = server.send(&host(id), &cookie, "", 200).await;
        assert!(
            private.contains(name) && !private.contains("<b>North") && !private.contains("<Top>")
        );
        assert!(private.contains(&format!("/owner/flights/{id}/sheet")));
        let display = server.send(&sheet(id), &cookie, "", 200).await;
        for forbidden in [
            A,
            B,
            csrf,
            "North",
            "South",
            "Top",
            "Bottom",
            "<form",
            "<a ",
            "x-caskhead-",
        ] {
            assert!(!display.contains(forbidden));
        }
        for n in first..first + 2 {
            let bottle = format!("{n:032x}");
            assert!(private.contains(&bottle));
            assert!(!display.contains(&bottle));
        }
        assert!(display.contains("Not scored"));
        sheets.push(display.split_once("\r\n\r\n").unwrap().1.to_owned());
    }
    assert_eq!(sheets[0], sheets[1]);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM flight")
            .fetch_one(&pool)
            .await
            .unwrap(),
        2
    );
    sqlx::query("UPDATE bottle SET archive_at=CURRENT_TIMESTAMP,revision=revision+1")
        .execute(&pool)
        .await
        .unwrap();
    let archived = server.send(&host(A), &cookie, "", 200).await;
    assert!(archived.to_ascii_lowercase().contains("archived"));
    assert!(
        server
            .send(&sheet(A), &cookie, "", 200)
            .await
            .ends_with(&sheets[0])
    );
}

#[tokio::test]
async fn reads_recheck_logout_after_database_wait() {
    for suffix in ["", "/sheet"] {
        let denied = logout_during_owner_read(&format!("{SETUP}/{A}{suffix}"), "").await;
        assert!(!denied.contains("<table") && !denied.contains(A));
    }
}
