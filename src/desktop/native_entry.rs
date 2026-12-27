//! Native new-release entry recovery after a lost successful reply.
use super::*;

#[cfg(all(feature = "ocr", unix))]
#[tokio::test]
async fn native_new_release_label_has_private_review_and_optional_photo() {
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};
    let _fixture = crate::PROCESS_FIXTURE_LOCK.lock().await;
    let dir = tempfile::tempdir().unwrap();
    let models = tempfile::tempdir().unwrap();
    let executable = models.path().join("engine");
    let shell = if Path::new("/bin/sh").is_file() {
        "/bin/sh".into()
    } else {
        std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|dir| dir.join("sh"))
            .find(|path| path.is_absolute() && path.is_file())
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    fs::write(&executable, format!("#!{shell}\nwhile IFS= read -r line; do :; done\nprintf 'Brand: North Oak\\nName: Coastal Reserve\\n0.75 L\\n'\n")).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    let engine = crate::media::ocr::Tesseract::new(executable, models.path().to_owned()).unwrap();
    let pool = crate::storage::open(dir.path()).await.unwrap();
    let owner = DesktopAccess::new().unwrap();
    let cookie = format!("{COOKIE}={}", owner.credential());
    let plain = TowerToHyperService::new(owner.router(8080, &pool).unwrap());
    let no_scan = plain.call(read("/owner/new", Some(&cookie))).await.unwrap();
    let no_scan = to_bytes(no_scan.into_body(), 64 * 1024).await.unwrap();
    assert!(
        !std::str::from_utf8(&no_scan)
            .unwrap()
            .contains("id=\"label-panel\"")
    );
    let service = TowerToHyperService::new(owner.router_with_label(8080, &pool, engine).unwrap());
    let page = service
        .call(read("/owner/new", Some(&cookie)))
        .await
        .unwrap();
    let page = to_bytes(page.into_body(), 64 * 1024).await.unwrap();
    let page = std::str::from_utf8(&page).unwrap();
    assert!(page.contains("id=\"label-panel\""));
    let field = |name: &str| {
        page.split_once(&format!("name=\"{name}\" value=\""))
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
    };
    let (csrf, draft) = (field("csrf"), field("draft"));
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, 2, 2);
        encoder
            .add_text_chunk("private".into(), "not retained".into())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[30; 4]).unwrap();
        writer.finish().unwrap();
    }
    let post = |path, origin, token, media_type, body: Body| {
        Request::post(path)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, origin)
            .header(header::COOKIE, &cookie)
            .header("x-caskhead-csrf", token)
            .header(header::CONTENT_TYPE, media_type)
            .body(body)
            .unwrap()
    };
    for (origin, token) in [("http://other.invalid", csrf), (ORIGIN, "wrong")] {
        let response = service
            .call(post(
                "/owner/new/ocr",
                origin,
                token,
                "image/png",
                Body::from(png.clone()),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
    let response = service
        .call(post(
            "/owner/new/ocr",
            ORIGIN,
            csrf,
            "image/png",
            Body::from(png),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let review: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(review["brands"][0]["value"], "North Oak");
    assert_eq!(review["names"][0]["value"], "Coastal Reserve");
    assert_eq!(review["volume_ml"][0]["source"], "0.75 L");
    let thumb = review["thumbnail_png"].as_str().unwrap();
    assert!(!thumb.contains("74455874"));
    assert!(!dir.path().join("photos").exists());
    let count = || sqlx::query_scalar::<_, i64>("SELECT count(*) FROM bottle").fetch_one(&pool);
    assert_eq!(count().await.unwrap(), 0);
    let mut purchase = serde_json::json!({"csrf": csrf, "draft": draft, "confirm":true,
        "name":"Edited Reserve", "brand":"Edited Oak", "capacity_ml":755, "location":""});
    let response = service
        .call(post(
            "/owner/new",
            ORIGIN,
            csrf,
            "application/json",
            Body::from(purchase.to_string()),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(!dir.path().join("photos").exists());
    // A second draft explicitly opts into the thumbnail from the scan.
    purchase["draft"] = "00112233445546778899aabbccddeeff1021324354654768899aabbccddeeff0".into();
    purchase["thumbnail_png"] = thumb.into();
    let response = service
        .call(post(
            "/owner/new/label",
            ORIGIN,
            csrf,
            "application/json",
            Body::from(purchase.to_string()),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(count().await.unwrap(), 2);
    let collection = crate::application::collection(&pool, &Default::default())
        .await
        .unwrap();
    let id = crate::domain::BottleId(0x1021324354654768899aabbccddeeff0u128.to_be_bytes());
    assert_eq!(collection.items.len(), 2);
    for item in collection.items {
        assert_eq!(item.has_photo, item.bottle.id == id);
    }
    let saved = crate::application::bottle_photo(&pool, id, 2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        saved.iter().map(|b| format!("{b:02x}")).collect::<String>(),
        thumb
    );
}

#[tokio::test]
async fn native_new_release_lost_reply_survives_restart_without_replay() {
    legacy_ui!(native native_new_release_lost_reply_survives_restart_without_replay);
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
