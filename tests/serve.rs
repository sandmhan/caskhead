use std::{process::Command, time::Duration};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

async fn request(addr: std::net::SocketAddr, method: &str, host: &str) -> String {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let message =
            format!("{method} /healthz HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        stream.write_all(message.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        response
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn loopback_health_is_minimal_and_read_only() {
    let listener = caskhead::web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    assert_eq!(addr.ip(), std::net::Ipv4Addr::LOCALHOST);
    let server = tokio::spawn(async move {
        caskhead::web::serve(
            listener,
            caskhead::web::router(addr.port()),
            std::future::pending(),
        )
        .await
        .unwrap();
    });
    let host = addr.to_string();
    let response = request(addr, "GET", &host).await;
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(headers.starts_with("HTTP/1.1 200 "));
    assert_eq!(body, "ok\n");
    assert!(
        request(addr, "GET", &format!("localhost:{}", addr.port()))
            .await
            .starts_with("HTTP/1.1 200 ")
    );
    assert!(
        request(addr, "POST", &host)
            .await
            .starts_with("HTTP/1.1 405 ")
    );
    for rejected in [
        format!("untrusted.invalid:{}", addr.port()),
        "localhost:0".into(),
        format!("{host}\r\nHost: untrusted.invalid"),
    ] {
        assert!(
            request(addr, "GET", &rejected)
                .await
                .starts_with("HTTP/1.1 4")
        );
    }
    server.abort();
}

#[tokio::test]
async fn reject_excess_headers_before_routing_and_still_serve_health() {
    let listener = caskhead::web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        caskhead::web::serve(
            listener,
            caskhead::web::router(addr.port()),
            std::future::pending(),
        )
        .await
        .unwrap();
    });
    for extra in [
        "\r\nX-Test: a".repeat(64),
        format!("\r\nX-Test: {}", "a".repeat(17_000)),
    ] {
        let response = request(addr, "GET", &format!("{addr}{extra}")).await;
        assert!(response.starts_with("HTTP/1.1 431 "));
    }
    assert!(
        request(addr, "GET", &addr.to_string())
            .await
            .starts_with("HTTP/1.1 200 ")
    );
    server.abort();
}

#[tokio::test]
async fn oversized_header_reply_survives_socket_close() {
    timeout(Duration::from_secs(5), async {
        let listener = caskhead::web::bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(caskhead::web::serve(
            listener,
            caskhead::web::router(addr.port()),
            async { stopped.await.unwrap() },
        ));
        let mut socket = TcpStream::connect(addr).await.unwrap();
        let value = "a".repeat(17_000);
        let request = format!("GET /healthz HTTP/1.1\r\nHost: {addr}\r\nX-Test: {value}\r\n\r\n");
        socket.write_all(request.as_bytes()).await.unwrap();
        // Wait for the server to close before consuming the response. Some
        // stacks report a reset separately even if the 431 is still readable.
        assert_eq!(socket.peek(&mut [0]).await.unwrap(), 1);
        stop.send(()).unwrap();
        server.await.unwrap().unwrap();
        assert!(socket.take_error().unwrap().is_none());
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with("HTTP/1.1 431 "));
        assert!(response.contains("\r\n\r\n"));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn listener_closes_after_one_request_even_with_a_pipeline() {
    let listener = caskhead::web::bind(0).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(caskhead::web::serve(
        listener,
        caskhead::web::router(addr.port()),
        std::future::pending(),
    ));
    let mut socket = TcpStream::connect(addr).await.unwrap();
    let get = format!("GET /healthz HTTP/1.1\r\nHost: {addr}\r\nConnection: keep-alive\r\n\r\n");
    socket.write_all(get.repeat(2).as_bytes()).await.unwrap();
    let mut response = String::new();
    timeout(Duration::from_secs(5), socket.read_to_string(&mut response))
        .await
        .unwrap()
        .unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(headers.starts_with("HTTP/1.1 200 "));
    assert_eq!(body, "ok\n");
    server.abort();
}

#[test]
fn invalid_data_directory_fails_before_startup() {
    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .arg("serve")
        .env("CASKHEAD_DATA_DIR", "")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("data directory"));
}

#[test]
fn bridge_command_requires_container_build() {
    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .args(["container-serve", "--help"])
        .output()
        .unwrap();
    let expected = if cfg!(feature = "container") { 0 } else { 2 };
    assert_eq!(output.status.code(), Some(expected));
    if cfg!(feature = "container") {
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains("--owner"));
        for native_only in ["--port", "--lan", "--accept-plaintext", "--tesseract"] {
            assert!(!help.contains(native_only));
        }
    }
}

#[test]
fn bridge_owner_option_requires_container_build_and_valid_storage() {
    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .args(["container-serve", "--owner"])
        .env("CASKHEAD_DATA_DIR", "")
        .output()
        .unwrap();
    // The empty path stops a valid command before any socket can be bound.
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr).contains("data directory"),
        cfg!(feature = "container"),
    );
}

#[tokio::test]
async fn health_accepts_implicit_port_only_for_http_default() {
    // Exercise the configured authority without binding a privileged port.
    for port in [80, 8080] {
        let listener = caskhead::web::bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            caskhead::web::serve(
                listener,
                caskhead::web::router(port),
                std::future::pending(),
            )
            .await
            .unwrap();
        });
        for name in ["127.0.0.1", "localhost"] {
            let status = if port == 80 { 200 } else { 400 };
            assert!(
                request(addr, "GET", name)
                    .await
                    .starts_with(&format!("HTTP/1.1 {status} "))
            );
            assert!(
                request(addr, "GET", &format!("{name}:{port}"))
                    .await
                    .starts_with("HTTP/1.1 200 ")
            );
            assert!(
                request(addr, "GET", &format!("{name}:81"))
                    .await
                    .starts_with("HTTP/1.1 400 ")
            );
        }
        server.abort();
    }
}

#[test]
fn incomplete_phone_opt_in_is_rejected_before_opening_storage() {
    // A file cannot serve as the data directory. Even a parser regression
    // must never open a real listener on the test host.
    let file = tempfile::NamedTempFile::new().unwrap();
    for flags in [
        &["--lan"][..],
        &["--owner", "--lan", "192.168.1.10:8081"],
        &["--lan", "192.168.1.10:8081", "--accept-plaintext"],
        &["--owner", "--accept-plaintext"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
            .arg("serve")
            .args(flags)
            .env("CASKHEAD_DATA_DIR", file.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(!String::from_utf8_lossy(&output.stderr).contains("storage error"));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn malformed_server_arguments_keep_usage_exit_when_stderr_fails() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("private-store");
    let sink = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .arg("--data-dir")
        .arg(&live)
        .args(["serve", "--port", "private-invalid"])
        .stderr(sink)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(!live.exists());
}

#[test]
fn malformed_server_arguments_do_not_disclose_values_or_open_storage() {
    let root = tempfile::tempdir().unwrap();
    let live = root.path().join("private-store");
    for args in [
        &["serve", "--port", "private-port"][..],
        &["serve", "--port=private-port"],
        &[
            "serve",
            "--owner",
            "--lan=private-lan",
            "--accept-plaintext",
        ],
        &["serve", "private-path"],
        &["serve", "--private-option"],
        #[cfg(feature = "container")]
        &["container-serve", "private-path"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
            .arg("--data-dir")
            .arg(&live)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        assert!(!diagnostic.contains("private-"), "{diagnostic}");
        assert!(diagnostic.contains(&format!("{} --help", args[0])));
        assert!(!live.exists());
    }
}

#[test]
fn invalid_ocr_flags_do_not_echo_private_paths() {
    let secret = "private-ocr-path";
    let relative = format!("--tessdata={secret}/eng");
    for paths in [
        ["--tesseract", secret].as_slice(),
        [relative.as_str()].as_slice(),
    ] {
        // Invalid paths cannot reach storage or bind either listener.
        let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
            .args([
                "serve",
                "--owner",
                "--lan",
                "192.168.1.10:8081",
                "--accept-plaintext",
            ])
            .args(paths)
            .env("CASKHEAD_DATA_DIR", "")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        assert!(diagnostic.contains("serve --help"));
        assert!(!diagnostic.contains(secret));
        assert!(!diagnostic.contains("data directory"));
    }
}

#[test]
fn explicit_phone_opt_in_still_requires_valid_storage() {
    // Stop before binding sockets, even on a host with this address.
    let output = Command::new(env!("CARGO_BIN_EXE_caskhead"))
        .args([
            "serve",
            "--owner",
            "--lan",
            "192.168.1.10:8081",
            "--accept-plaintext",
        ])
        .env("CASKHEAD_DATA_DIR", "")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("data directory"));
}
