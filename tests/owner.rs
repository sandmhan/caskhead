//! Synthetic launch tokens and loopback only. Never print responses or secrets.
use std::{net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

struct Server {
    addr: SocketAddr,
    task: tokio::task::JoinHandle<()>,
    dir: tempfile::TempDir,
    launch: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Server {
    async fn start() -> Self {
        let listener = caskhead::web::bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let router = caskhead::web::owner_router(addr.port(), dir.path()).unwrap();
        let file = std::fs::read_dir(dir.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert!(file.file_name().to_str().unwrap().starts_with("owner-"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
        let launch = std::fs::read_to_string(file.path())
            .unwrap()
            .trim()
            .to_string();
        assert_eq!(launch.len(), 64);
        let task = tokio::spawn(async move {
            caskhead::web::serve(listener, router, std::future::pending())
                .await
                .unwrap();
        });
        Self {
            addr,
            task,
            dir,
            launch,
        }
    }

    async fn send(&self, route: &str, headers: &str, body: &str, status: u16) -> String {
        timeout(Duration::from_secs(5), async {
            let mut conn = TcpStream::connect(self.addr).await.unwrap();
            let request = format!("{route} HTTP/1.1\r\nHost: {}\r\n{headers}Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", self.addr, body.len());
            conn.write_all(request.as_bytes()).await.unwrap();
            let mut response = String::new();
            conn.read_to_string(&mut response).await.unwrap();
            assert!(response.starts_with(&format!("HTTP/1.1 {status} ")), "unexpected status: {}", response.lines().next().unwrap_or_default());
            assert!(!response.contains(&self.launch));
            for header in ["cache-control: no-store", "referrer-policy: no-referrer", "x-content-type-options: nosniff", "frame-ancestors 'none'"] {
                assert!(response.contains(header));
            }
            response
        }).await.unwrap()
    }

    fn origin(&self) -> String {
        format!("Origin: http://{}\r\n", self.addr)
    }

    async fn login(&self) -> String {
        let body = format!("token={}", self.launch);
        let response = self
            .send("POST /owner/login", &self.origin(), &body, 303)
            .await;
        assert!(response.contains("location: /owner\r\n"));
        assert!(std::fs::read_dir(self.dir.path()).unwrap().next().is_none());
        let cookie = response
            .lines()
            .find_map(|l| l.strip_prefix("set-cookie: "))
            .unwrap();
        for attr in ["HttpOnly", "SameSite=Strict", "Path=/owner"] {
            assert!(cookie.contains(attr));
        }
        assert!(!cookie.contains("Domain="));
        format!("Cookie: {}\r\n", cookie.split(';').next().unwrap())
    }
}

#[tokio::test]
async fn rejects_cross_origin_rebinding_replay_and_oversize() {
    let server = Server::start().await;
    server.send("GET /owner", "", "", 401).await;
    let page = server.send("GET /owner/login", "", "", 200).await;
    assert!(page.contains("type=\"password\""));
    let body = format!("token={}", server.launch);
    for headers in [
        String::new(),
        "Origin: null\r\n".into(),
        "Origin: http://untrusted.invalid\r\n".into(),
        format!("{}{}", server.origin(), server.origin()),
    ] {
        server.send("POST /owner/login", &headers, &body, 403).await;
    }
    server
        .send(
            "POST /owner/login",
            &format!("{}Host: untrusted.invalid\r\n", server.origin()),
            &body,
            400,
        )
        .await;
    server
        .send(
            "POST /owner/login",
            &server.origin(),
            &"x".repeat(1024),
            413,
        )
        .await;
    server
        .send(
            "POST /owner/login",
            &server.origin(),
            &format!("token={}", "0".repeat(64)),
            401,
        )
        .await;
    let cookie = server.login().await;
    server
        .send("POST /owner/login", &server.origin(), &body, 401)
        .await;
    server
        .send("GET /owner", &format!("{cookie}{cookie}"), "", 401)
        .await;
    let next = Server::start().await;
    next.send("GET /owner", &cookie, "", 401).await;
    next.send("POST /owner/login", &next.origin(), &body, 401)
        .await;
}

#[tokio::test]
async fn logout_requires_current_cookie_origin_and_csrf() {
    let server = Server::start().await;
    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = page
        .split_once("name=\"csrf\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    assert_eq!(csrf.len(), 64);
    assert!(!cookie.contains(csrf));
    let body = format!("csrf={csrf}");
    let headers = format!("{}{cookie}", server.origin());
    // Loopback cookies share a host across ports. A different live server's
    // cookie must not read this account or sign it out, even with valid CSRF.
    let other = Server::start().await;
    let wrong_cookie = other.login().await;
    server.send("GET /owner", &wrong_cookie, "", 401).await;
    server
        .send(
            "POST /owner/logout",
            &format!("{}{wrong_cookie}", server.origin()),
            &body,
            401,
        )
        .await;
    server.send("GET /owner", &cookie, "", 200).await;
    server.send("POST /owner/logout", &cookie, &body, 403).await;
    server
        .send("POST /owner/logout", &server.origin(), &body, 401)
        .await;
    server
        .send(
            "POST /owner/logout",
            &headers,
            &format!("csrf={}", "0".repeat(64)),
            403,
        )
        .await;
    let response = server
        .send("POST /owner/logout", &headers, &body, 303)
        .await;
    assert!(response.contains("Max-Age=0"));
    server.send("GET /owner", &cookie, "", 401).await;
}
