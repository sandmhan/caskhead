//! Paired PNG scan contract using synthetic images over loopback only.
use caskhead::{
    application::phone_credentials::PhoneSessions,
    web::{self, lan_address::LanAddress},
};
use std::{net::SocketAddr, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::{Mutex, oneshot},
};

#[path = "support/phone_http.rs"]
mod phone_http;
use phone_http::{HOST, ORIGIN, post, post_as};

fn png(width: u32, height: u32, color: png::ColorType, pixels: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        let mut writer = encoder.write_header().unwrap();
        if !pixels.is_empty() {
            writer.write_image_data(pixels).unwrap();
        }
        writer.finish().unwrap();
    }
    bytes
}

fn fixture_png(modules: &str, rotate: bool) -> Vec<u8> {
    let mut row = vec![255; 36];
    for module in modules.bytes() {
        row.extend([if module == b'1' { 0 } else { 255 }; 3]);
    }
    row.extend([255; 36]);
    let height = 80;
    if rotate {
        let rotated: Vec<_> = row.iter().flat_map(|&pixel| [pixel; 80]).collect();
        png(
            height,
            row.len() as u32,
            png::ColorType::Grayscale,
            &rotated,
        )
    } else {
        png(
            row.len() as u32,
            height,
            png::ColorType::Grayscale,
            &row.repeat(height as usize),
        )
    }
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
async fn paired_png_contract_and_protections() {
    let dir = tempfile::tempdir().unwrap();
    let pool = caskhead::storage::open(dir.path()).await.unwrap();
    let mut observer = pool.acquire().await.unwrap();
    let before: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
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
    let scan = async |headers: &str, body: &[u8], status| {
        post_as(addr, "/scan/png", headers, "image/png", body, status).await
    };

    for line in include_str!("../fixtures/retail-codes.txt").lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        let &[format, digits, gtin, modules] = fields.as_slice() else {
            panic!("bad fixture")
        };
        let image = fixture_png(modules, format == "UPC_E");
        if gtin == "reject" {
            let response = scan(&auth, &image, 204).await;
            protected(&response);
        } else {
            let response = scan(&auth, &image, 200).await;
            protected(&response);
            let (head, body) = response.split_once("\r\n\r\n").unwrap();
            assert!(
                head.lines()
                    .any(|line| line == "content-type: application/json")
            );
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(body).unwrap(),
                serde_json::json!({"format":format,"digits":digits,"gtin14":gtin})
            );
        }
    }
    let blank = png(160, 80, png::ColorType::Grayscale, &vec![255; 160 * 80]);
    let modules = include_str!("../fixtures/retail-codes.txt")
        .lines()
        .next()
        .unwrap()
        .split_ascii_whitespace()
        .last()
        .unwrap();
    let rgba = |alpha| {
        let mut row = [255, 255, 255, 255].repeat(36);
        for module in modules.bytes() {
            let sample = if module == b'1' { 0 } else { 255 };
            row.extend([sample, sample, sample, alpha].repeat(3));
        }
        row.extend([255, 255, 255, 255].repeat(36));
        png(
            (row.len() / 4) as u32,
            16,
            png::ColorType::Rgba,
            &row.repeat(16),
        )
    };
    let opaque = rgba(255);
    let mut trailing = opaque.clone();
    trailing.push(0);
    let reply = scan(&auth, &opaque, 200).await;
    protected(&reply);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(reply.split_once("\r\n\r\n").unwrap().1).unwrap(),
        serde_json::json!({"format":"UPC_A","digits":"001234567895","gtin14":"00001234567895"})
    );
    for image in [&blank, &rgba(0)] {
        protected(&scan(&auth, image, 204).await);
    }
    for image in [
        b"not a png".as_slice(),
        &opaque[..opaque.len() - 1],
        &trailing,
        b"",
    ] {
        protected(&scan(&auth, image, 422).await);
    }
    let oversized = png(5001, 4000, png::ColorType::Grayscale, &[]);
    protected(&scan(&auth, &oversized, 413).await);
    // Reject the declared size without asking the client to send ten MiB.
    let mut socket = TcpStream::connect(addr).await.unwrap();
    let headers = format!(
        "POST /scan/png HTTP/1.1\r\nHost: {HOST}\r\n{auth}Content-Type: image/png\r\nExpect: 100-continue\r\nContent-Length: {}\r\n\r\n",
        caskhead::media::MAX_PHOTO_BYTES + 1
    );
    socket.write_all(headers.as_bytes()).await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    assert!(response.starts_with("HTTP/1.1 413 "));
    assert!(response.ends_with("\r\n\r\n"));
    protected(&response);
    protected(&post_as(addr, "/scan/png?x=1", &auth, "image/png", &blank, 400).await);
    protected(&post_as(addr, "/scan/png", &auth, "text/plain", &blank, 415).await);
    protected(&scan(&format!("{auth}Content-Encoding: gzip\r\n"), &blank, 415).await);
    // A duplicate Host whose value is also wrong is rejected like a mismatched Host.
    protected(&scan(&format!("{auth}Host: other.invalid\r\n"), &blank, 403).await);
    for denied in [
        ORIGIN.to_owned(),
        format!("{ORIGIN}Cookie: {cookie}\r\n"),
        format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: wrong\r\n"),
        format!("Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n"),
        format!("Origin: http://other.invalid\r\nCookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n"),
        format!("{auth}Origin: http://other.invalid\r\n"),
        format!("{auth}Host: {HOST}\r\n"),
    ] {
        protected(&scan(&denied, &blank, 403).await);
    }
    // Unauthorized clients must be rejected without waiting for their body.
    let mut socket = TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "POST /scan/png HTTP/1.1\r\nHost: {HOST}\r\n{ORIGIN}Content-Type: image/png\r\nContent-Length: 100\r\n\r\n"
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    tokio::time::timeout(
        std::time::Duration::from_secs(2),
        socket.read_to_string(&mut response),
    )
    .await
    .expect("authorization waited for body")
    .unwrap();
    assert!(response.starts_with("HTTP/1.1 403 "));
    assert!(response.ends_with("\r\n\r\n"));
    protected(&response);
    sessions.lock().await.revoke();
    protected(&scan(&auth, &blank, 403).await);
    let after: i64 = sqlx::query_scalar("PRAGMA data_version")
        .fetch_one(&mut *observer)
        .await
        .unwrap();
    assert_eq!(before, after, "scan committed a database write");
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn revocation_while_reading_body_prevents_decode() {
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
    let image = png(160, 80, png::ColorType::Grayscale, &vec![255; 160 * 80]);
    let mut socket = TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "POST /scan/png HTTP/1.1\r\nHost: {HOST}\r\n{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\nContent-Type: image/png\r\nExpect: 100-continue\r\nTransfer-Encoding: chunked\r\n\r\n"
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    // Hyper sends 100 only once the handler starts polling the upload. Without
    // this synchronization, revocation could win before initial authorization.
    const EXPECTED: &[u8] = b"HTTP/1.1 100 Continue\r\n\r\n";
    let mut interim = [0; EXPECTED.len()];
    socket.read_exact(&mut interim).await.unwrap();
    assert_eq!(interim, EXPECTED);
    let auth = format!("{ORIGIN}Cookie: {cookie}\r\nX-Caskhead-Csrf: {csrf}\r\n");
    protected(&post_as(addr, "/scan/png", &auth, "image/png", &image, 429).await);
    tokio::time::timeout(std::time::Duration::from_secs(2), sessions.lock())
        .await
        .expect("slow upload held the session lock")
        .revoke();
    socket
        .write_all(format!("{:x}\r\n", image.len()).as_bytes())
        .await
        .unwrap();
    socket.write_all(&image).await.unwrap();
    socket.write_all(b"\r\n0\r\n\r\n").await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    assert!(response.starts_with("HTTP/1.1 403 "));
    assert!(response.ends_with("\r\n\r\n"));
    protected(&response);
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn pairing_only_router_does_not_expose_png_scan() {
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router(address, sessions);
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    post_as(addr, "/scan/png", ORIGIN, "image/png", b"", 404).await;
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
