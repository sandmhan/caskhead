//! Native new-release entry recovery after a lost successful reply.
use super::*;

#[tokio::test]
async fn native_new_release_lost_reply_survives_restart_without_replay() {
    let dir = tempfile::tempdir().unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    let first = DesktopAccess::new().unwrap();
    let old_cookie = format!("{COOKIE}={}", first.credential());
    let service = TowerToHyperService::new(first.router(8080, &pool).unwrap());
    let page = service
        .call(read("/owner/new", Some(&old_cookie)))
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    let field = |name: &str| {
        html.split_once(&format!("name=\"{name}\" value=\""))
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .to_owned()
    };
    let old_csrf = field("csrf");
    let draft = field("draft");
    assert_eq!(draft.len(), 64);
    assert!(draft.bytes().all(|b| b.is_ascii_hexdigit()));
    let (release, bottle) = draft.split_at(32);
    assert_ne!(release, bottle);
    let write = |cookie: &str, csrf: &str, name: &str| {
        let body = serde_json::json!({
            "csrf": csrf, "draft": draft, "confirm": true,
            "name": name, "brand": "Synthetic distiller", "capacity_ml": 750,
            "location": "Synthetic shelf", "purchase_date": "2024-01-02",
            "cost_minor": "4200", "currency": "USD"
        });
        Request::post("/owner/new")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let saved = service
        .call(write(&old_cookie, &old_csrf, "Synthetic rye"))
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    // The commit succeeded, but the native client never received the response.
    drop(saved);
    drop(first);
    drop(service);
    pool.close().await;
    drop(pool);

    let pool = crate::storage::open(dir.path()).await.unwrap();
    let fresh = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", fresh.credential());
    let service = TowerToHyperService::new(fresh.router(8080, &pool).unwrap());
    for request in [
        read(COLLECTION, Some(&old_cookie)),
        write(&old_cookie, &old_csrf, "Synthetic rye"),
    ] {
        assert_eq!(
            service.call(request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        service
            .call(write(&cookie, &old_csrf, "Synthetic rye"))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let page = service.call(read(COLLECTION, Some(&cookie))).await.unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let body = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    let saved_id = format!("Bottle ID: {bottle}");
    assert_eq!(html.matches(&saved_id).count(), 1);
    let card = html
        .split(r#"<li class="bottle-card">"#)
        .filter_map(|part| part.split_once("</li>"))
        .map(|(card, _)| card)
        .find(|card| card.contains(&saved_id))
        .unwrap();
    assert!(card.contains(&format!("Release ID: {release}")));
    assert!(card.contains("Synthetic rye"));
    assert!(card.contains("Location: Synthetic shelf"));
    let csrf = html
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    for name in ["Synthetic rye", "Overwrite attempt"] {
        assert_eq!(
            service
                .call(write(&cookie, csrf, name))
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
    }

    type Row = (
        String,
        String,
        String,
        Option<String>,
        i64,
        i64,
        String,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT lower(hex(b.id)), lower(hex(r.id)), r.name, r.brand, b.capacity_ml, b.remaining_ml, b.status, b.purchase_date, b.cost_minor, b.currency, b.location
         FROM bottle b JOIN release r ON b.release_id = r.id"
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(
        rows,
        vec![(
            bottle.into(),
            release.into(),
            "Synthetic rye".into(),
            Some("Synthetic distiller".into()),
            750,
            750,
            "sealed".into(),
            Some("2024-01-02".into()),
            Some(4200),
            Some("USD".into()),
            Some("Synthetic shelf".into())
        )]
    );
    let counts: (i64, i64) =
        sqlx::query_as("SELECT (SELECT count(*) FROM release), (SELECT count(*) FROM bottle)")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(counts, (1, 1));
}
