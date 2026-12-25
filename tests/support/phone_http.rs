//! Synthetic phone headers over loopback. Never print the PIN or response.
use std::net::SocketAddr;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

pub const HOST: &str = "192.168.1.10:8080";
pub const ORIGIN: &str = "Origin: http://192.168.1.10:8080\r\n";

pub async fn post(addr: SocketAddr, path: &str, headers: &str, body: &[u8], status: u16) -> String {
    post_as(addr, path, headers, "text/plain", body, status).await
}

pub async fn post_as(
    addr: SocketAddr,
    path: &str,
    headers: &str,
    media_type: &str,
    body: &[u8],
    status: u16,
) -> String {
    let mut socket = TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {HOST}\r\n{headers}Content-Type: {media_type}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    socket.write_all(body).await.unwrap();
    let mut response = String::new();
    socket
        .read_to_string(&mut response)
        .await
        .unwrap_or_else(|error| {
            panic!(
                "reading phone POST (expected {status}, {} request bytes): {error}",
                body.len()
            )
        });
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
