//! Bound resources before a request reaches Axum's route-level limits.
use axum::{Router, extract::ConnectInfo};
use hyper::{
    Request,
    body::Incoming,
    server::conn::http1,
    service::{Service, service_fn},
};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::{io, time::Duration};
use tokio::{io::AsyncReadExt, net::TcpListener, task::JoinSet, time::timeout};

const CONNECTIONS: usize = 32;
const HEADER_BYTES: usize = 16 * 1024;
const HEADERS: Duration = Duration::from_secs(5);
const LIFETIME: Duration = Duration::from_secs(15);
const DISCARD_BYTES: u64 = 16 * 1024;
const DISCARD_GRACE: Duration = Duration::from_millis(100);

/// Serve one HTTP/1 request per connection. Drop excess sockets without
/// reading them. On shutdown, stop accepting and drain existing connections
/// within their original deadlines. Client errors never reach the log.
/// Each request gets `ConnectInfo<SocketAddr>` from the accepted socket,
/// not from forwarding headers.
///
/// ```no_run
/// # async fn example() -> std::io::Result<()> {
/// use caskhead::web;
/// let listener = web::bind(8080).await?;
/// web::serve(listener, web::router(8080), async { let _ = tokio::signal::ctrl_c().await; }).await
/// # }
/// ```
pub async fn serve(
    listener: TcpListener,
    router: Router,
    shutdown: impl Future<Output = ()>,
) -> io::Result<()> {
    tokio::pin!(shutdown);
    let mut active = JoinSet::new();
    let result = loop {
        // Reap completed tasks before admitting another socket. Neither idle
        // clients nor completed handles can grow an unbounded task queue.
        tokio::select! {
            biased;
            _ = &mut shutdown => break Ok(()),
            done = active.join_next(), if !active.is_empty() => {
                if let Some(Err(_)) = done {
                    break Err(io::Error::other("HTTP task failed"));
                }
            }
            accepted = listener.accept() => {
                let (mut socket, peer) = match accepted {
                    Ok(connection) => connection,
                    Err(e) if matches!(e.kind(), io::ErrorKind::ConnectionAborted | io::ErrorKind::Interrupted | io::ErrorKind::ConnectionReset) => continue,
                    Err(e) => break Err(e),
                };
                if active.len() >= CONNECTIONS {
                    continue;
                }
                let service = TowerToHyperService::new(router.clone());
                let service = service_fn(move |mut request: Request<Incoming>| {
                    request.extensions_mut().insert(ConnectInfo(peer));
                    service.call(request)
                });
                active.spawn(timeout(LIFETIME, async move {
                    let connection = http1::Builder::new()
                        .keep_alive(false)
                        .max_headers(64)
                        .max_header_size(HEADER_BYTES)
                        .max_buf_size(HEADER_BYTES)
                        .timer(TokioTimer::new())
                        .header_read_timeout(HEADERS)
                        .serve_connection(TokioIo::new(&mut socket), service);
                    let _ = connection.await;
                    // Hyper shuts down writes after the response. Keep the read
                    // half briefly: a rejected POST body can arrive just after
                    // the headers, and dropping unread input can reset TCP.
                    // Neither a trickle nor a second request extends the deadline.
                    let mut tail = socket.take(DISCARD_BYTES);
                    let _ = timeout(
                        DISCARD_GRACE,
                        tokio::io::copy(&mut tail, &mut tokio::io::sink()),
                    ).await;
                }));
            }
        }
    };
    drop(listener);
    while let Some(done) = active.join_next().await {
        if done.is_err() {
            return Err(io::Error::other("HTTP task failed"));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpStream,
        sync::oneshot,
    };

    #[tokio::test]
    async fn connect_info_uses_tcp_peer_not_forwarding_headers() {
        use axum::routing::get;
        use std::net::SocketAddr;

        let listener = web::bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let router = Router::new().route(
            "/",
            get(|ConnectInfo(peer): ConnectInfo<SocketAddr>| async move { peer.to_string() }),
        );
        let (stop, stopped) = oneshot::channel();
        let server = tokio::spawn(serve(listener, router, async {
            let _ = stopped.await;
        }));

        timeout(Duration::from_secs(5), async {
            let mut socket = TcpStream::connect(addr).await.unwrap();
            let peer = socket.local_addr().unwrap();
            let request = format!(
                "GET / HTTP/1.1\r\nHost: {addr}\r\n\
                 Forwarded: for=\"192.0.2.10:12345\"\r\n\
                 X-Forwarded-For: 198.51.100.5\r\n\
                 X-Forwarded-Port: 23456\r\n\
                 X-Real-IP: 203.0.113.5\r\n\r\n"
            );
            socket.write_all(request.as_bytes()).await.unwrap();
            let mut response = String::new();
            socket.read_to_string(&mut response).await.unwrap();
            assert!(response.starts_with("HTTP/1.1 200 "), "{response}");
            let (_, body) = response.split_once("\r\n\r\n").unwrap();
            assert_eq!(body, peer.to_string());

            stop.send(()).unwrap();
            server.await.unwrap().unwrap();
        })
        .await
        .expect("loopback request or shutdown timed out");
    }

    #[tokio::test]
    async fn overall_deadline_closes_a_stalled_response_during_shutdown() {
        use axum::{body::Body, routing::get};
        use tokio_stream::StreamExt;

        let listener = web::bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let router = Router::new().route(
            "/",
            get(|| async {
                let first = tokio_stream::once(Ok::<_, io::Error>("started"));
                Body::from_stream(first.chain(tokio_stream::pending()))
            }),
        );
        let (stop, stopped) = oneshot::channel();
        let server = tokio::spawn(serve(listener, router, async {
            stopped.await.unwrap();
        }));
        let start = tokio::time::Instant::now();
        timeout(Duration::from_secs(18), async {
            let mut socket = TcpStream::connect(addr).await.unwrap();
            socket
                .write_all(format!("GET / HTTP/1.1\r\nHost: {addr}\r\n\r\n").as_bytes())
                .await
                .unwrap();
            // Prove the request passed header processing and the client saw
            // a body chunk before we ask the listener to drain.
            let mut reply = Vec::new();
            while !reply.windows(7).any(|w| w == b"started") {
                assert_ne!(socket.read_buf(&mut reply).await.unwrap(), 0);
            }
            assert!(reply.starts_with(b"HTTP/1.1 200 "));
            stop.send(()).unwrap();
            socket.read_to_end(&mut reply).await.unwrap();
            assert!(start.elapsed() >= Duration::from_secs(15));
            server.await.unwrap().unwrap();
        })
        .await
        .expect("stalled response outlived the 15-second deadline and scheduling allowance");
    }

    #[tokio::test]
    async fn saturation_and_incomplete_headers_do_not_block_shutdown() {
        let listener = web::bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel();
        let server = tokio::spawn(serve(listener, web::router(addr.port()), async {
            stopped.await.unwrap();
        }));
        let mut clients = Vec::new();
        for _ in 0..CONNECTIONS {
            let mut socket = TcpStream::connect(addr).await.unwrap();
            socket
                .write_all(b"GET /healthz HTTP/1.1\r\n")
                .await
                .unwrap();
            clients.push(socket);
        }
        let mut excess = TcpStream::connect(addr).await.unwrap();
        let mut byte = [0];
        assert_eq!(
            timeout(Duration::from_secs(2), excess.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
        // An admitted client can finish while the listener drains. Keep
        // the other clients open so only the header deadline frees them.
        stop.send(()).unwrap();
        let mut admitted = clients.pop().unwrap();
        admitted
            .write_all(format!("Host: {addr}\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut response = String::new();
        timeout(
            Duration::from_secs(2),
            admitted.read_to_string(&mut response),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(response.starts_with("HTTP/1.1 200 "));
        timeout(HEADERS + Duration::from_secs(3), server)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        for mut client in clients {
            assert_eq!(client.read(&mut byte).await.unwrap(), 0);
        }
    }
}
