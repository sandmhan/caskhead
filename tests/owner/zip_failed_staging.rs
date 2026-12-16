//! F16/N03 (#8): a failed ZIP stage must not bypass session revocation.
use super::{Server, csrf_value};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use hyper::service::Service;
use hyper_util::service::TowerToHyperService;
use std::{future::poll_fn, task::Poll};

const POST: &str = "POST /owner/backup.zip";

fn assert_private_failure(reply: &str) {
    let lower = reply.to_ascii_lowercase();
    assert!(!lower.contains("content-disposition:"));
    assert!(!lower.contains("application/zip"));
    for private in [
        "private sample",
        "no such table",
        "caskhead.sqlite3",
        "csrf=",
    ] {
        assert!(!lower.contains(private), "failure exposed {private}");
    }
}

#[tokio::test]
async fn failed_zip_staging_rechecks_logout_and_ignores_filter_reset() {
    for logout in [false, true] {
        let server = Server::start().await;
        // The ZIP snapshot opens its own connection. Break only this private
        // fixture so preparation fails even with an active, valid session.
        let pool = caskhead::storage::open(server.dir.path()).await.unwrap();
        sqlx::query("DROP TABLE photo")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;

        let cookie = server.login().await;
        let page = server.send("GET /owner", &cookie, "", 200).await;
        let csrf = csrf_value(&page);
        let headers = format!("{}{cookie}", server.origin());
        let confirmation = format!("csrf={csrf}&confirm=full");
        let request = || {
            Request::post("/owner/backup.zip")
                .header("host", server.addr.to_string())
                .header("origin", format!("http://{}", server.addr))
                .header(
                    "cookie",
                    cookie.strip_prefix("Cookie: ").unwrap().trim_end(),
                )
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(confirmation.clone()))
                .unwrap()
        };
        let router = TowerToHyperService::new(server.router.clone());
        // On this current-thread runtime, stop polling the admitted handler
        // while it awaits the spawned ZIP task. A second request in the same
        // turn proves that the first already owns the shared transfer slot.
        let mut read = Box::pin(router.call(request()));
        poll_fn(|cx| {
            assert!(read.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        assert_eq!(router.call(request()).await.unwrap().status(), 429);
        if logout {
            server
                .send("POST /owner/logout", &headers, &format!("csrf={csrf}"), 303)
                .await;
        } else {
            server
                .filters(
                    &headers,
                    &serde_json::json!({"csrf": csrf, "clear": true}).to_string(),
                    303,
                )
                .await;
        }
        let reply = read.await.unwrap();
        assert_eq!(reply.status(), if logout { 401 } else { 500 });
        assert_eq!(reply.headers()["cache-control"], "no-store");
        assert!(!reply.headers().contains_key("content-disposition"));
        assert!(!reply.headers().contains_key("content-type"));
        assert!(to_bytes(reply.into_body(), 1024).await.unwrap().is_empty());

        if !logout {
            // Failure releases the shared download slot; the next attempt
            // reaches the same storage failure rather than remaining busy.
            let retry = server.send(POST, &headers, &confirmation, 500).await;
            assert_private_failure(&retry);
        }
    }
}
