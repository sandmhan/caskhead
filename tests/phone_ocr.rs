//! Paired OCR contract using synthetic images and a local executable double.
#![cfg(all(feature = "ocr", unix))]

use caskhead::{
    application::phone_credentials::PhoneSessions,
    media::ocr::Tesseract,
    web::{self, lan_address::LanAddress},
};
use std::{
    env, fs,
    net::SocketAddr,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::{Mutex, oneshot},
};

#[path = "support/phone_http.rs"]
mod phone_http;
use phone_http::{HOST, ORIGIN, post, post_as};

const TEXT: &str = "Name: First\nName: Second\n12 years 15 years\n46% 50%\n750 ml 1 l\n";
// Synthetic 1x1 grayscale JPEG, generated from a single pixel using cjpeg.
const JPEG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
    0x00, 0x01, 0x00, 0x00, 0xff, 0xdb, 0x00, 0x43, 0x00, 0x08, 0x06, 0x06, 0x07, 0x06, 0x05, 0x08,
    0x07, 0x07, 0x07, 0x09, 0x09, 0x08, 0x0a, 0x0c, 0x14, 0x0d, 0x0c, 0x0b, 0x0b, 0x0c, 0x19, 0x12,
    0x13, 0x0f, 0x14, 0x1d, 0x1a, 0x1f, 0x1e, 0x1d, 0x1a, 0x1c, 0x1c, 0x20, 0x24, 0x2e, 0x27, 0x20,
    0x22, 0x2c, 0x23, 0x1c, 0x1c, 0x28, 0x37, 0x29, 0x2c, 0x30, 0x31, 0x34, 0x34, 0x34, 0x1f, 0x27,
    0x39, 0x3d, 0x38, 0x32, 0x3c, 0x2e, 0x33, 0x34, 0x32, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x01,
    0x00, 0x01, 0x01, 0x01, 0x11, 0x00, 0xff, 0xc4, 0x00, 0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, 0xff, 0xc4, 0x00, 0x14,
    0x10, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0xff, 0xda, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x00, 0x29, 0x7f, 0xff, 0xd9,
];

fn image(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().unwrap();
        if !pixels.is_empty() {
            writer.write_image_data(pixels).unwrap();
        }
        writer.finish().unwrap();
    }
    bytes
}

fn command(name: &str) -> PathBuf {
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("OCR fixture needs {name}"))
}

// Like tests/ocr.rs, keep script creation and execution together. A fork in
// another test can inherit a writable script descriptor until exec (ETXTBSY).
// This test binary has its own process, so it needs its own fixture lock.
static ENGINE_FIXTURE: Mutex<()> = Mutex::const_new(());

fn engine(dir: &Path, body: &str) -> Tesseract {
    let shell = if Path::new("/bin/sh").is_file() {
        PathBuf::from("/bin/sh")
    } else {
        command("sh")
    };
    std::os::unix::fs::symlink(command("cat"), dir.join("cat")).unwrap();
    let executable = dir.join("ocr double");
    fs::write(
        &executable,
        format!(
            "#!{}\n\"$4/cat\" > \"$4/input.png\" || exit 1\n{body}\n",
            shell.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
    Tesseract::new(executable, dir.to_path_buf()).unwrap()
}

fn protected(response: &str) {
    let (head, _) = response.split_once("\r\n\r\n").unwrap();
    for header in [
        "cache-control: no-store",
        "referrer-policy: no-referrer",
        "x-content-type-options: nosniff",
        "default-src 'none'",
        "frame-ancestors 'none'",
    ] {
        assert!(head.contains(header), "missing {header}");
    }
    assert!(!head.contains("set-cookie:"));
    assert!(!head.contains("access-control-allow-origin:"));
}

async fn paired(addr: SocketAddr, sessions: &Arc<Mutex<PhoneSessions>>) -> (String, String) {
    let pin = sessions.lock().await.challenge().unwrap();
    let response = post(addr, "/pair/redeem", ORIGIN, pin.digits(), 200).await;
    let (head, csrf) = response.split_once("\r\n\r\n").unwrap();
    let cookie = head
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .unwrap()
        .split_once(';')
        .unwrap()
        .0;
    (cookie.to_owned(), csrf.to_owned())
}

#[tokio::test]
async fn paired_ocr_returns_all_sourced_suggestions_without_writes() {
    let dir = tempfile::tempdir_in(env::temp_dir().canonicalize().unwrap()).unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let mut observer = pool.acquire().await.unwrap();
    let before: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    let _fixture = ENGINE_FIXTURE.lock().await;
    let engine = engine(
        dir.path(),
        "printf 'Name: First\\nName: Second\\n12 years 15 years\\n46%% 50%%\\n750 ml 1 l\\n'",
    );
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router_with_ocr(address, sessions.clone(), &pool, engine);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let mut page = TcpStream::connect(addr).await.unwrap();
    page.write_all(format!("GET /mobile HTTP/1.1\r\nHost: {HOST}\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut response = String::new();
    page.read_to_string(&mut response).await.unwrap();
    protected(&response);
    assert!(response.contains(r#"<template id="mobile-entry" data-label-reader>"#));
    assert!(!response.contains("ocr double"));

    let (cookie, csrf) = paired(addr, &sessions).await;
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    let png = image(1, 1, &[42]);

    // Denied or malformed requests must not launch the engine.
    for headers in [
        ORIGIN.to_owned(),
        auth.trim_start_matches(ORIGIN).to_owned(),
        format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: wrong\r\n"),
    ] {
        protected(&post_as(addr, "/ocr", &headers, "image/png", &png, 403).await);
    }
    // The JPEG client does not broaden the OCR API: check the media type and
    // the encoded bytes independently before the engine can be invoked.
    for (media_type, body, status) in [
        ("image/jpeg", JPEG, 415),
        ("image/jpeg", png.as_slice(), 415),
        ("image/png", JPEG, 422),
    ] {
        let response = post_as(addr, "/ocr", &auth, media_type, body, status).await;
        protected(&response);
        assert!(response.ends_with("\r\n\r\n"));
        assert!(!dir.path().join("input.png").exists());
    }
    protected(&post_as(addr, "/ocr", &auth, "image/png", b"not a png", 422).await);
    let oversized = image(5001, 4000, &[]);
    protected(&post_as(addr, "/ocr", &auth, "image/png", &oversized, 413).await);
    assert!(!dir.path().join("input.png").exists());

    let response = post_as(addr, "/ocr", &auth, "image/png", &png, 200).await;
    protected(&response);
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(
        head.lines()
            .any(|line| line == "content-type: application/json")
    );
    let mut result: serde_json::Value = serde_json::from_str(body).unwrap();
    let preview = result
        .as_object_mut()
        .unwrap()
        .remove("thumbnail_png")
        .unwrap();
    assert!(preview.as_str().unwrap().starts_with("89504e470d0a1a0a"));
    assert_eq!(
        result,
        serde_json::json!({
            "text": TEXT,
            "brands": [],
            "names": [{"value":"First","source":"Name: First"}, {"value":"Second","source":"Name: Second"}],
            "age_years": [{"value":12,"source":"12 years"}, {"value":15,"source":"15 years"}],
            "abv": [{"value":4600,"source":"46%"}, {"value":5000,"source":"50%"}],
            "volume_ml": [{"value":750,"source":"750 ml"}, {"value":1000,"source":"1 l"}]
        })
    );
    assert!(dir.path().join("input.png").is_file());

    // A declared over-limit body must be rejected before upload.
    let mut socket = TcpStream::connect(addr).await.unwrap();
    socket.write_all(format!("POST /ocr HTTP/1.1\r\nHost: {HOST}\r\n{auth}Content-Type: image/png\r\nExpect: 100-continue\r\nContent-Length: {}\r\n\r\n", caskhead::media::MAX_PHOTO_BYTES + 1).as_bytes()).await.unwrap();
    let mut response = String::new();
    tokio::time::timeout(Duration::from_secs(2), socket.read_to_string(&mut response))
        .await
        .unwrap()
        .unwrap();
    assert!(response.starts_with("HTTP/1.1 413 "));
    assert!(response.ends_with("\r\n\r\n"));
    protected(&response);
    sessions.lock().await.revoke();
    protected(&post_as(addr, "/ocr", &auth, "image/png", &png, 403).await);
    let after: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    assert_eq!(before, after, "OCR committed a database write");
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn opted_in_label_thumbnail_survives_restart_with_edited_bottle() {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let _fixture = ENGINE_FIXTURE.lock().await;
    let engine = engine(
        dir.path(),
        "printf 'North Oak\\nCoastal Reserve\\n75 cl\\n'",
    );
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router_with_ocr(address, sessions.clone(), &pool, engine);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        let _ = stopped.await;
    }));
    let (cookie, csrf) = paired(addr, &sessions).await;
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    let png = image(384, 192, &vec![42; 384 * 192]);
    let response = post_as(addr, "/ocr", &auth, "image/png", &png, 200).await;
    let (_, body) = response.split_once("\r\n\r\n").unwrap();
    let review: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(review["brands"][0]["value"], "North Oak");
    assert_eq!(review["names"][0]["value"], "Coastal Reserve");
    assert_eq!(review["volume_ml"][0]["value"], 750);
    assert!(!dir.path().join("photos").exists());
    let thumbnail = review["thumbnail_png"].as_str().unwrap();
    let draft = "00112233445546778899aabbccddeeff1021324354654768899aabbccddeeff0";
    let mut purchase = serde_json::json!({"draft": draft, "confirm": false,
        "name":"Corrected Reserve", "brand":"Corrected Oak", "capacity_ml":751, "location":"",
        "thumbnail_png":thumbnail});
    post_as(
        addr,
        "/bottles/label",
        &auth,
        "application/json",
        purchase.to_string().as_bytes(),
        422,
    )
    .await;
    purchase["confirm"] = true.into();
    purchase["thumbnail_png"] = "89504e470d0a1a0a".into();
    post_as(
        addr,
        "/bottles/label",
        &auth,
        "application/json",
        purchase.to_string().as_bytes(),
        422,
    )
    .await;
    assert!(!dir.path().join("photos").exists());
    purchase["thumbnail_png"] = thumbnail.into();
    let json = purchase.to_string();
    // A photo storage failure must not leave a partially saved bottle or release.
    let photo_dir = dir.path().join("photos");
    fs::write(&photo_dir, b"not a directory").unwrap();
    post_as(
        addr,
        "/bottles/label",
        &auth,
        "application/json",
        json.as_bytes(),
        500,
    )
    .await;
    fs::remove_file(&photo_dir).unwrap();
    post_as(
        addr,
        "/bottles/label",
        &auth,
        "application/json",
        json.as_bytes(),
        201,
    )
    .await;
    post_as(
        addr,
        "/bottles/label",
        &auth,
        "application/json",
        json.as_bytes(),
        409,
    )
    .await;
    sessions.lock().await.revoke();
    post_as(
        addr,
        "/bottles/label",
        &auth,
        "application/json",
        json.as_bytes(),
        403,
    )
    .await;
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
    pool.close().await;
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let (name, brand, volume, id, revision, width, height): (
        String,
        String,
        i64,
        Vec<u8>,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        "SELECT r.name, r.brand, b.capacity_ml, b.id, b.revision, p.width, p.height
         FROM release r JOIN bottle b ON r.id=b.release_id JOIN photo p ON p.bottle_id=b.id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (name.as_str(), brand.as_str(), volume, width, height),
        ("Corrected Reserve", "Corrected Oak", 751, 192, 96)
    );
    let png = caskhead::application::bottle_photo(
        &pool,
        caskhead::domain::BottleId(id.try_into().unwrap()),
        revision,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        png.iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>(),
        thumbnail
    );
    assert_eq!(
        std::fs::read_dir(dir.path().join("photos"))
            .unwrap()
            .count(),
        1
    );
}

#[tokio::test]
async fn revocation_during_ocr_suppresses_the_result_and_does_not_block() {
    let dir = tempfile::tempdir_in(env::temp_dir().canonicalize().unwrap()).unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    std::os::unix::fs::symlink(command("sleep"), dir.path().join("sleep")).unwrap();
    let _fixture = ENGINE_FIXTURE.lock().await;
    let engine = engine(
        dir.path(),
        r#"echo started > "$4/started"
while [ ! -f "$4/release" ]; do "$4/sleep" 0.02 || exit 1; done
printf 'Name: Withheld\n'"#,
    );
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router_with_ocr(address, sessions.clone(), &pool, engine);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let (cookie, csrf) = paired(addr, &sessions).await;
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    let png = image(1, 1, &[42]);
    let request = post_as(addr, "/ocr", &auth, "image/png", &png, 403);
    let revoke = async {
        while !dir.path().join("started").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        protected(&post_as(addr, "/scan/png", &auth, "image/png", &png, 429).await);
        sessions.lock().await.revoke();
        fs::write(dir.path().join("release"), []).unwrap();
    };
    let (response, ()) = tokio::join!(request, async {
        tokio::time::timeout(Duration::from_secs(3), revoke)
            .await
            .unwrap();
    });
    protected(&response);
    let (cookie, csrf) = paired(addr, &sessions).await;
    let fresh = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    let response = post_as(addr, "/ocr", &fresh, "image/png", &png, 200).await;
    assert!(response.contains("Withheld"));
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn failed_engine_returns_empty_503_and_does_not_save() {
    let dir = tempfile::tempdir_in(env::temp_dir().canonicalize().unwrap()).unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let mut observer = pool.acquire().await.unwrap();
    let before: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    let _fixture = ENGINE_FIXTURE.lock().await;
    let engine = engine(
        dir.path(),
        r#"printf 'Name: Partial\n' && printf 'private diagnostic' >&2 && echo failed > "$4/failed"
exit 7"#,
    );
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router_with_ocr(address, sessions.clone(), &pool, engine);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let (cookie, csrf) = paired(addr, &sessions).await;
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    let response = post_as(addr, "/ocr", &auth, "image/png", &image(1, 1, &[42]), 503).await;
    protected(&response);
    assert!(response.ends_with("\r\n\r\n"));
    // An unavailable executable would also return 503, without ever sending
    // partial output for the adapter to discard.
    assert!(
        dir.path().join("failed").is_file(),
        "OCR double did not reach its failure path"
    );
    let after: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    assert_eq!(before, after);
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn native_pair_mounts_ocr_only_on_the_explicitly_configured_phone_router() {
    use axum::{body::Body, http::Request};
    use hyper::service::Service;
    use hyper_util::service::TowerToHyperService;

    let dir = tempfile::tempdir_in(env::temp_dir().canonicalize().unwrap()).unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let engine = Tesseract::new(dir.path().join("not-installed"), dir.path().to_owned()).unwrap();
    let (desktop, configured) =
        web::paired_routers_with_ocr(8080, address.clone(), &pool, engine).unwrap();
    let (_, plain) = web::paired_routers(8080, address, &pool).unwrap();
    for (router, host, media_type, status) in [
        (
            desktop,
            "127.0.0.1:8080",
            "application/x-www-form-urlencoded",
            404,
        ),
        (plain, HOST, "image/png", 404),
        (configured, HOST, "image/png", 403),
    ] {
        let request = Request::post("/ocr")
            .header("host", host)
            .header("origin", format!("http://{host}"))
            .header("content-type", media_type)
            .extension(axum::extract::ConnectInfo(SocketAddr::from((
                [192, 168, 1, 20],
                8081,
            ))))
            .body(Body::empty())
            .unwrap();
        let response = TowerToHyperService::new(router)
            .call(request)
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), status);
    }
}

#[tokio::test]
async fn plain_entry_router_does_not_expose_ocr() {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router_with_entry(address, sessions.clone(), &pool);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let (cookie, csrf) = paired(addr, &sessions).await;
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    post_as(addr, "/ocr", &auth, "image/png", &image(1, 1, &[42]), 404).await;
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
