//! Exercise the opt-in router without changing process-global config for other tests.
use super::{Server, csrf_value, paused_collection};
use serde_json::{Value, json};
use std::{process::Command, time::Duration};

const API: &str = "GET /owner/ui/collection/1";
const SCRIPT: &str = "GET /owner/ui/assets/owner.js";

#[tokio::test]
async fn candidate() {
    if std::env::var("CASKHEAD_UI").as_deref() != Ok("candidate") {
        let server = Server::start().await;
        for path in SPECIALIST {
            server.send(path, "", "", 404).await;
        }
        server.send(API, "", "", 404).await;
        server.send("GET /owner/ui/overview", "", "", 404).await;
        server.send(SCRIPT, "", "", 404).await;
        server.send("GET /owner/ui/drafts", "", "", 404).await;
        server.send("GET /owner/ui/bottle", "", "", 404).await;
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "ui::candidate", "--nocapture"])
                .env("CASKHEAD_UI", "candidate")
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    specialists().await;
    super::dashboard::overview().await;
    guards_and_snapshot().await;
    filtered_order().await;
    withheld_after_logout_and_deadline().await;
}

const SPECIALIST: [&str; 3] = [
    "GET /owner/ui/tools",
    "GET /owner/ui/transfers",
    "GET /owner/ui/assets/appearance.js",
];

fn skip_to_content(page: &str) {
    let first_link = page.split_once("<a ").unwrap().1;
    assert!(first_link.starts_with("class=\"skip\" href=\"#content\">Skip to content</a>"));
    assert!(page.contains("<main id=\"content\" tabindex=\"-1\""));
}

async fn specialists() {
    let server = Server::start().await;
    for path in SPECIALIST {
        server.send(path, "", "", 401).await;
    }
    let cookie = server.login().await;
    let shell = server.send("GET /owner/collection", &cookie, "", 200).await;
    for path in SPECIALIST {
        assert!(shell.contains(&path[4..]));
        let page = server.send(path, &cookie, "", 200).await;
        assert!(!page.contains(csrf_value(&shell)) && !page.contains("Private sample"));
        server.send(&format!("{path}?bad"), &cookie, "", 400).await;
    }
    let tools = server.send(SPECIALIST[0], &cookie, "", 200).await;
    skip_to_content(&tools);
    for route in ["flights", "saved-flights", "infinity", "sets"] {
        let path = format!("/owner/{route}");
        assert!(tools.contains(&path));
        let page = server.send(&format!("GET {path}"), &cookie, "", 200).await;
        assert!(page.contains("/owner/ui/tools") && page.contains("appearance.js"));
    }
    let files = server.send(SPECIALIST[1], &cookie, "", 200).await;
    skip_to_content(&files);
    assert!(files.contains("/owner/import") && files.contains("/owner#full-backup"));
    let import = server.send("GET /owner/import", &cookie, "", 200).await;
    assert!(import.contains("/owner/ui/transfers"));
    let settings = server.send("GET /owner", &cookie, "", 200).await;
    assert!(
        settings.contains("christmas-toggle")
            && settings.contains("appearance-mode")
            && !settings.contains("pair/challenge")
    );
}

async fn guards_and_snapshot() {
    let (server, started, resume) = paused_collection().await;
    for path in [
        API,
        SCRIPT,
        "GET /owner/collection",
        "GET /owner/ui/legacy/1",
    ] {
        let denied = server.send(path, "", "", 401).await;
        assert!(denied.contains("text/html"));
    }
    let cookie = server.login().await;
    let shell = server.send("GET /owner/collection", &cookie, "", 200).await;
    let csrf = csrf_value(&shell);
    assert!(shell.contains("/owner/ui/legacy/1") && shell.contains("/owner/ui/assets/owner.js"));
    skip_to_content(&shell);
    assert!(!shell.contains("draft") && !shell.contains("Private sample"));
    let headers = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\n");
    for (asset, mime) in [
        (SCRIPT, "text/javascript"),
        ("GET /owner/ui/assets/owner.css", "text/css"),
    ] {
        let result = server.send(asset, &cookie, "", 200).await;
        assert!(result.contains(mime) && !result.contains(csrf));
    }
    server
        .send("GET /owner/ui/assets/missing.js", &cookie, "", 404)
        .await;
    server.send(API, &cookie, "", 403).await;
    server
        .send(API, &format!("{cookie}X-Caskhead-Csrf: wrong\r\n"), "", 403)
        .await;
    server
        .send(
            API,
            &format!("{headers}X-Caskhead-Csrf: {csrf}\r\n"),
            "",
            403,
        )
        .await;
    server
        .send(API, &format!("{headers}Host: invalid\r\n"), "", 400)
        .await;
    for path in [
        "/owner/collection/01",
        "/owner/ui/legacy/+1",
        "/owner/ui/collection/0",
        "/owner/ui/collection/4294967296",
        "/owner/ui/collection/1?q",
    ] {
        server.send(&format!("GET {path}"), &headers, "", 400).await;
    }
    let change = async {
        tokio::time::timeout(Duration::from_secs(3), started.notified())
            .await
            .unwrap();
        server
            .filters(
                &format!("{}{cookie}", server.origin()),
                &json!({"csrf":csrf,"clear":true}).to_string(),
                303,
            )
            .await;
        resume.notify_one();
    };
    let (conflict, ()) = tokio::join!(server.send(API, &headers, "", 409), change);
    assert!(!conflict.contains("Private sample"));
    let reply = server.send(API, &headers, "", 200).await;
    assert!(reply.contains("application/json"));
    let data: Value = serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(
        data,
        serde_json::from_str::<Value>(include_str!("../../fixtures/owner-page.json")).unwrap()
    );
    let drafts = "GET /owner/ui/drafts";
    let exact = "GET /owner/ui/bottle";
    for route in [drafts, exact] {
        server.send(route, &cookie, "", 403).await;
    }
    let mut ids = std::collections::HashSet::new();
    for _ in 0..2 {
        let reply = server.send(drafts, &headers, "", 200).await;
        let d: Value = serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(d["desktop"], false);
        assert_eq!(d["ocr"], false);
        for (key, len) in [("new", 64), ("reuse", 32)] {
            let s = d[key].as_str().unwrap();
            assert_eq!(s.len(), len);
            for chunk in s.as_bytes().chunks(32) {
                assert_eq!(chunk[12], b'4');
                assert!(ids.insert(chunk.to_vec()));
            }
        }
    }
    server.send(exact, &headers, "", 400).await;
    let selector = format!(
        "X-Caskhead-Bottle: {}\r\n",
        data["items"][0]["bottle"].as_str().unwrap()
    );
    server
        .send(exact, &format!("{headers}{selector}{selector}"), "", 400)
        .await;
    let one = server
        .send(exact, &format!("{headers}{selector}"), "", 200)
        .await;
    assert_eq!(
        serde_json::from_str::<Value>(one.split_once("\r\n\r\n").unwrap().1).unwrap(),
        data["items"][0]
    );
    server
        .send(
            exact,
            &format!("{headers}X-Caskhead-Bottle: {:032x}\r\n", 998),
            "",
            404,
        )
        .await;
    let legacy = server
        .send("GET /owner/ui/legacy/1", &cookie, "", 200)
        .await;
    assert!(
        legacy.contains("Private sample")
            && legacy.contains(data["items"][0]["bottle"].as_str().unwrap())
    );
    let empty = server
        .send("GET /owner/ui/collection/4294967295", &headers, "", 200)
        .await;
    assert!(empty.contains("\"items\":[]"));
    server
        .send(
            "POST /owner/logout",
            &format!("{}{cookie}", server.origin()),
            &format!("csrf={csrf}"),
            303,
        )
        .await;
    for path in [SCRIPT, API] {
        server.send(path, &headers, "", 401).await;
    }
}

async fn filtered_order() {
    let server = super::scale_fixture::seeded().await;
    let cookie = server.login().await;
    let shell = server
        .send("GET /owner/collection/2", &cookie, "", 200)
        .await;
    let csrf = csrf_value(&shell);
    let headers = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\n");
    let form = json!({"csrf":csrf,"search":"Cedar","kind":"","location":"","tag":"","status":"sealed","sort":"name","archived":false});
    server
        .filters(
            &format!("{}{cookie}", server.origin()),
            &form.to_string(),
            303,
        )
        .await;
    // A stale second tab must not reset the first tab's selection.
    server
        .filters(
            &format!("{}{cookie}X-Caskhead-Filters: 0\r\n", server.origin()),
            &json!({"csrf":csrf,"clear":true}).to_string(),
            409,
        )
        .await;
    for (version, expected) in [("0", 409), ("1", 200), ("01", 409)] {
        server
            .send(
                &format!("GET /owner/ui/actions/{version}/2"),
                &cookie,
                "",
                expected,
            )
            .await;
    }
    for n in [1, 2, 40, 41] {
        let legacy = server
            .send(&format!("GET /owner/ui/legacy/{n}"), &cookie, "", 200)
            .await;
        let reply = server
            .send(&format!("GET /owner/ui/collection/{n}"), &headers, "", 200)
            .await;
        let data: Value = serde_json::from_str(reply.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(data["applied"]["search"], "Cedar");
        assert_eq!(data["has_more"], n < 40);
        assert_eq!(data["page"], n);
        let ids: Vec<_> = legacy
            .split("data-bottle=\"")
            .skip(1)
            .map(|s| &s[..32])
            .collect();
        assert_eq!(ids.len(), if n <= 40 { 25 } else { 0 });
        assert_eq!(
            data["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["bottle"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ids
        );
    }
}

async fn withheld_after_logout_and_deadline() {
    let actions = "GET /owner/ui/actions/0/1";
    let overview = "GET /owner/ui/overview";
    for (url, logout) in [
        (API, true),
        (API, false),
        (actions, false),
        (overview, false),
    ] {
        let (server, started, resume) = paused_collection().await;
        let cookie = server.login().await;
        let shell = server.send("GET /owner/collection", &cookie, "", 200).await;
        let csrf = csrf_value(&shell);
        let headers = format!("{cookie}X-Caskhead-Csrf: {csrf}\r\n");
        let change = async {
            tokio::time::timeout(Duration::from_secs(3), started.notified())
                .await
                .unwrap();
            if logout {
                server
                    .send(
                        "POST /owner/logout",
                        &format!("{}{cookie}", server.origin()),
                        &format!("csrf={csrf}"),
                        303,
                    )
                    .await;
                resume.notify_one();
            }
        };
        let (reply, ()) = tokio::join!(
            server.send(url, &headers, "", if logout { 401 } else { 408 }),
            change
        );
        assert!(!reply.contains("Private sample") && !reply.contains(csrf));
        if logout {
            assert!(reply.contains("Sign-in required"));
        } else if url == overview {
            assert!(reply.contains("Overview unavailable") && !reply.contains("<table"));
        } else if url == actions {
            assert!(reply.contains("Try the first page"));
        }
    }
}
