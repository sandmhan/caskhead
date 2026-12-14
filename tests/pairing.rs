//! Exercise the phone-only router over a private loopback server. No LAN bind.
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

const HOST: &str = "192.168.1.10:8080";
const ORIGIN: &str = "Origin: http://192.168.1.10:8080\r\n";

async fn post(addr: SocketAddr, path: &str, headers: &str, body: &[u8], status: u16) -> String {
    let mut socket = TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {HOST}\r\n{headers}Content-Type: text/plain\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    socket.write_all(body).await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    assert!(
        response.starts_with(&format!("HTTP/1.1 {status} ")),
        "expected {status}"
    );
    if status != 200 {
        assert!(!response.to_ascii_lowercase().contains("set-cookie:"));
        assert!(response.ends_with("\r\n\r\n"));
        if status != 404 {
            assert!(response.contains("\r\ncache-control: no-store\r\n"));
            assert!(response.contains("\r\nreferrer-policy: no-referrer\r\n"));
        }
    }
    response
}

#[tokio::test]
async fn only_a_matching_request_can_pair_and_revocation_stops_reuse() {
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let pin = sessions.lock().await.challenge().unwrap();
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router(address.clone(), sessions.clone());
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let path = "/pair/redeem";
    for private in ["/pair/challenge", "/pair/revoke", "/owner/backup.zip"] {
        post(addr, private, ORIGIN, b"", 404).await;
    }
    post(addr, path, "", pin.digits(), 403).await;
    post(
        addr,
        path,
        "Origin: http://other.invalid\r\n",
        pin.digits(),
        403,
    )
    .await;
    post(addr, path, &ORIGIN.repeat(2), pin.digits(), 403).await;
    post(
        addr,
        path,
        &format!("{ORIGIN}Host: {HOST}\r\n"),
        pin.digits(),
        403,
    )
    .await;
    post(addr, "/pair/redeem?pin=x", ORIGIN, pin.digits(), 400).await;
    for extra in ["Content-Type: text/plain", "Content-Encoding: gzip"] {
        post(
            addr,
            path,
            &format!("{ORIGIN}{extra}\r\n"),
            pin.digits(),
            415,
        )
        .await;
    }
    post(addr, path, ORIGIN, b"123456789", 413).await;
    let response = post(addr, path, ORIGIN, pin.digits(), 200).await;
    post(addr, path, ORIGIN, pin.digits(), 401).await;
    let (head, csrf) = response.split_once("\r\n\r\n").unwrap();
    let cookie = head
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .unwrap();
    let mut request = axum::http::Request::post("/bottles")
        .header("host", HOST)
        .header("origin", address.origin())
        .header("cookie", cookie.split_once(';').unwrap().0)
        .body(())
        .unwrap();
    let mut state = sessions.lock().await;
    assert!(!address.authorize_entry_write(request.headers(), &mut state));
    request
        .headers_mut()
        .insert("x-caskhead-csrf", csrf.parse().unwrap());
    assert!(address.authorize_entry_write(request.headers(), &mut state));
    state.revoke();
    assert!(!address.authorize_entry_write(request.headers(), &mut state));
    drop(state);
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn malformed_attempts_charge_the_socket_ip_even_across_challenges() {
    let sessions = Arc::new(Mutex::new(PhoneSessions::default()));
    let address = LanAddress::parse("192.168.1.10", 8080).unwrap();
    let router = web::phone_router(address, sessions.clone());
    let listener = web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let server = tokio::spawn(web::serve(listener, router, async {
        stopped.await.unwrap()
    }));
    let path = "/pair/redeem";
    for attempt in 1..=5 {
        sessions.lock().await.challenge().unwrap();
        let headers = format!("{ORIGIN}X-Forwarded-For: 192.0.2.{attempt}\r\n");
        if attempt == 1 {
            post(addr, path, &headers, b"123456789", 413).await;
        } else {
            post(addr, path, &headers, b"notapin!", 401).await;
        }
    }
    let pin = sessions.lock().await.challenge().unwrap();
    post(addr, path, ORIGIN, pin.digits(), 401).await;
    // Denial was the transport peer limit, not challenge consumption.
    let peer = "192.0.2.77".parse().unwrap();
    assert!(sessions.lock().await.redeem(peer, pin.digits()).is_some());
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
