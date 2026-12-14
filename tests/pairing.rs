//! Exercise the phone-only router over a private loopback server. No LAN bind.
use caskhead::{
    application::phone_credentials::PhoneSessions,
    web::{self, lan_address::LanAddress},
};
use std::sync::Arc;
use tokio::sync::{Mutex, oneshot};

#[path = "support/phone_http.rs"]
mod phone_http;
use phone_http::{HOST, ORIGIN, post};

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
    for private in [
        "/bottles",
        "/pair/challenge",
        "/pair/revoke",
        "/owner/pair/challenge",
        "/owner/pair/revoke",
        "/owner/backup.zip",
    ] {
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
