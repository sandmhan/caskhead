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
    assert!(setup.contains(r#"<a href="/owner">Owner session</a>"#));
    assert!(!setup.contains(r#"<a href="/owner">Desktop settings</a>"#));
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
async fn only_confirmed_host_can_change_scores_then_unlock_a_separate_display() {
    const CHANGE: &str = "POST /owner/flights/change";
    let server = Server::start().await;
    let host = format!("{SETUP}/{A}");
    let sheet = format!("{host}/sheet");
    let results = format!("{host}/results");
    server.send(&results, "", "", 401).await;
    let cookie = server.login().await;
    let account = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&account);
    let headers = format!("{}{cookie}", server.origin());
    let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO release(id,name) VALUES (zeroblob(16),'<b>North'), (unhex(printf('%032x',1)),'South');
         INSERT INTO bottle(id,release_id,capacity_ml,remaining_ml,status,location)
           SELECT id,id,700,50,'opened','Private shelf' FROM release;",
    ).execute(&pool).await.unwrap();
    let draft = json!({"csrf":csrf,"draft":A,"count":2,"confirm":true,"search":""});
    server
        .request(SAVE, &headers, "application/json", draft.to_string(), 201)
        .await;
    let private = server.send(&host, &cookie, "", 200).await;
    assert!(private.contains(csrf) && private.contains("/owner/flight-actions.js"));
    assert!(!private.contains("/results"));
    assert!(private.contains("data-revision=\"1\"") && private.contains("Slot 2: Not scored"));
    assert!(private.contains("North") && private.contains("South"));
    server
        .send(&format!("{results}?show=true"), &cookie, "", 400)
        .await;
    let script = server
        .send("GET /owner/flight-actions.js", "", "", 200)
        .await;
    assert!(script.contains("text/javascript") && !script.contains(csrf));
    assert!(script.ends_with(include_str!("../../src/web/owner/flight_actions.js")));
    let send = async |h: &str, data: String, status| {
        server
            .request(CHANGE, h, "application/json", data, status)
            .await
    };
    let mut score = json!({"csrf":csrf,"confirm":true,"flight":A,"revision":"1","action":"score","slot":1,"rating":"0.0"});
    send(&cookie, score.to_string(), 403).await;
    send(&server.origin(), score.to_string(), 401).await;
    server.send(CHANGE, &headers, &score.to_string(), 415).await;
    send(&headers, " ".repeat(4097), 413).await;
    for (key, value, status) in [
        ("csrf", json!("bad"), 403),
        ("confirm", json!(false), 422),
        ("slot", json!(3), 422),
        ("rating", json!("10.1"), 422),
        ("flight", json!(B), 404),
    ] {
        let mut bad = score.clone();
        bad[key] = value;
        let error = send(&headers, bad.to_string(), status).await;
        assert!(!error.contains(csrf) && !error.contains(A));
    }
    let initial = server.send(&sheet, &cookie, "", 200).await;
    let changed = send(&headers, score.to_string(), 204).await;
    assert!(changed.ends_with("\r\n\r\n"));
    let scored = server.send(&host, &cookie, "", 200).await;
    assert!(scored.contains("data-revision=\"2\"") && scored.contains("Slot 1: 0.0"));
    send(&headers, score.to_string(), 409).await;
    assert!(
        server
            .send(&sheet, &cookie, "", 200)
            .await
            .contains("<td>0.0</td>")
    );
    let clear =
        json!({"csrf":csrf,"confirm":true,"flight":A,"revision":"2","action":"clear","slot":1});
    send(&headers, clear.to_string(), 204).await;
    let cleared = server.send(&host, &cookie, "", 200).await;
    assert!(cleared.contains("data-revision=\"3\"") && cleared.contains("Slot 1: Not scored"));
    assert!(
        server
            .send(&sheet, &cookie, "", 200)
            .await
            .ends_with(initial.split_once("\r\n\r\n").unwrap().1)
    );
    score["rating"] = json!("9.5");
    score["revision"] = json!("3");
    send(&headers, score.to_string(), 204).await;
    let blind = server.send(&sheet, &cookie, "", 200).await;
    assert!(blind.contains("<td>9.5</td>") && !blind.contains("North") && !blind.contains("South"));
    let mut reveal =
        json!({"csrf":csrf,"confirm":true,"flight":A,"revision":"3","action":"reveal"});
    send(&headers, reveal.to_string(), 409).await;
    let denied = server.send(&results, &cookie, "", 404).await;
    assert!(!denied.contains("North") && !denied.contains("South"));
    send(
        &headers,
        reveal.to_string().replacen('{', r#"{"slot":null,"#, 1),
        400,
    )
    .await;
    reveal["revision"] = json!("4");
    send(&headers, reveal.to_string(), 204).await;
    score["revision"] = json!("5");
    send(&headers, score.to_string(), 409).await;
    reveal["revision"] = json!("5");
    send(&headers, reveal.to_string(), 409).await;
    let closed = server.send(&host, &cookie, "", 200).await;
    assert!(closed.contains("permanently closed") && !closed.contains("id=\"scoring\""));
    assert!(
        closed.contains("/results")
            && !closed.contains(csrf)
            && !closed.contains("/owner/flight-actions.js")
    );
    assert!(
        server
            .send(&sheet, &cookie, "", 200)
            .await
            .ends_with(blind.split_once("\r\n\r\n").unwrap().1)
    );
    let shown = server.send(&results, &cookie, "", 200).await;
    for forbidden in [
        A,
        csrf,
        "<b>North",
        "Private shelf",
        "<form",
        "<a ",
        &"0".repeat(32),
    ] {
        assert!(!shown.contains(forbidden));
    }
    assert!(shown.contains("&lt;b&gt;North") && shown.contains("South"));
    assert_eq!(
        private.find("North") < private.find("South"),
        shown.find("North") < shown.find("South")
    );
    assert!(shown.find("9.5").unwrap() < shown.find("Not scored").unwrap());
}

#[tokio::test]
async fn owner_flight_routes_are_absent_from_phone_and_health_routers() {
    use axum::{body::Body, http::Request};
    use caskhead::web;
    use hyper::service::Service;
    use hyper_util::service::TowerToHyperService;

    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let lan = web::lan_address::LanAddress::parse("192.168.1.10", 8081).unwrap();
    for router in [
        web::router(8081),
        web::phone_router_with_entry(lan, Default::default(), &pool),
    ] {
        let service = TowerToHyperService::new(router);
        for (method, path) in [
            ("GET", format!("/owner/flights/{A}")),
            ("GET", format!("/owner/flights/{A}/sheet")),
            ("GET", format!("/owner/flights/{A}/results")),
            ("GET", "/owner/flight-actions.js".to_owned()),
            ("POST", "/owner/flights/change".to_owned()),
        ] {
            let reply = service
                .call(
                    Request::builder()
                        .method(method)
                        .uri(path)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(reply.status(), 404);
        }
    }
}

#[tokio::test]
async fn reads_recheck_logout_after_database_wait() {
    for suffix in ["", "/sheet", "/results"] {
        let denied = logout_during_owner_read(&format!("{SETUP}/{A}{suffix}"), "").await;
        assert!(!denied.contains("<table") && !denied.contains(A));
    }
}
