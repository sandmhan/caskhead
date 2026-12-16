//! F14 (#8): a failed CSV preparation must not mask stale or revoked access.
use super::{csrf_value, csv_body, paused_collection};
use serde_json::json;
use std::time::Duration;
use tokio::time::timeout;

const EXPORT: &str = "GET /owner/export.csv";
const PRIVATE_NAME: &str = "Private sample";

enum DuringStaging {
    Unchanged,
    Reset,
    ResetThenLogout,
}

#[tokio::test]
async fn current_selection_gets_redacted_staging_error_and_can_retry() {
    failed_staging(DuringStaging::Unchanged, 500).await;
}

#[tokio::test]
async fn filter_reset_takes_precedence_over_staging_error() {
    failed_staging(DuringStaging::Reset, 409).await;
}

#[tokio::test]
async fn logout_after_reset_takes_precedence_over_stale_filters_and_staging_error() {
    failed_staging(DuringStaging::ResetThenLogout, 401).await;
}

async fn failed_staging(change: DuringStaging, status: u16) {
    let (server, started, resume) = paused_collection().await;
    // Use a separate pool to break and later restore the CSV tag projection in
    // this disposable store, without consuming the server's first connection.
    let fixture = caskhead::storage::open(server.dir.path()).await.unwrap();
    sqlx::query("ALTER TABLE bottle_tag RENAME TO private_csv_tags")
        .execute(&fixture)
        .await
        .unwrap();

    let cookie = server.login().await;
    let page = server.send("GET /owner", &cookie, "", 200).await;
    let csrf = csrf_value(&page);
    let mutation = format!("{}{cookie}", server.origin());
    server
        .filters(
            &mutation,
            &json!({"csrf": csrf, "search": PRIVATE_NAME, "kind": "", "location": "",
                "tag": "", "status": "", "sort": "name", "archived": false})
            .to_string(),
            303,
        )
        .await;
    let headers =
        |version| format!("{cookie}X-Caskhead-Csrf: {csrf}\r\nX-Caskhead-Filters: {version}\r\n");
    let initial = headers(1);
    let read = server.send(EXPORT, &initial, "", status);
    let change_while_staging = async {
        timeout(Duration::from_secs(3), started.notified())
            .await
            .unwrap();
        // The first request has already passed admission and owns the slot.
        server.send(EXPORT, &initial, "", 429).await;
        if !matches!(change, DuringStaging::Unchanged) {
            server
                .filters(
                    &mutation,
                    &json!({"csrf": csrf, "clear": true}).to_string(),
                    303,
                )
                .await;
        }
        if matches!(change, DuringStaging::ResetThenLogout) {
            server
                .send(
                    "POST /owner/logout",
                    &mutation,
                    &format!("csrf={csrf}"),
                    303,
                )
                .await;
        }
        resume.notify_one();
    };
    let (reply, ()) = tokio::join!(read, change_while_staging);
    let (head, _) = reply.split_once("\r\n\r\n").unwrap();
    for (name, value) in head.lines().skip(1).filter_map(|line| line.split_once(':')) {
        let name = name.to_ascii_lowercase();
        assert!(!matches!(
            name.as_str(),
            "content-disposition" | "x-caskhead-csv-records"
        ));
        if name == "content-type" {
            assert!(
                !value
                    .trim_start()
                    .to_ascii_lowercase()
                    .starts_with("text/csv")
            );
        }
    }
    let session = cookie.trim_end().split_once('=').unwrap().1;
    for private in [
        PRIVATE_NAME,
        "00000000-0000-0000-0000-000000000000",
        "bottle_id",
        "bottle_tag",
        "private_csv_tags",
        "no such table",
        "caskhead.sqlite3",
        csrf,
        session,
    ] {
        assert!(
            !reply.contains(private),
            "error response exposed private or CSV data"
        );
    }

    // Logout closes this router's session; reuse is observable only for 500/409.
    if !matches!(change, DuringStaging::ResetThenLogout) {
        sqlx::query("ALTER TABLE private_csv_tags RENAME TO bottle_tag")
            .execute(&fixture)
            .await
            .unwrap();
        let current = if matches!(change, DuringStaging::Reset) {
            2
        } else {
            1
        };
        let retry = server.send(EXPORT, &headers(current), "", 200).await;
        assert!(csv_body(&retry, "caskhead.csv").contains(PRIVATE_NAME));
    }
}
