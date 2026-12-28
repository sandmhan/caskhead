//! Loopback asset delivery for the desktop owner pages (N01, #18 and #7).
use super::{Server, offline_assets};

#[tokio::test]
async fn desktop_pages_serve_their_local_assets() {
    super::legacy_ui!(desktop_pages_serve_their_local_assets);
    let server = Server::start().await;
    assert_page_assets(
        &server,
        "GET /owner/login",
        "",
        "<h1>Sign in</h1>",
        &[
            "/owner/app.webmanifest",
            "/owner/collection.css",
            "/owner/form.js",
            "/owner/icon-180.png",
        ],
    )
    .await;

    let cookie = server.login().await;
    let pages: [(&str, &str, &[&str]); 5] = [
        (
            "GET /owner",
            "<h1>Signed in to Caskhead</h1>",
            &[
                "/owner/backup.js",
                "/owner/collection.css",
                "/owner/form.js",
                "/owner/history.js",
            ],
        ),
        (
            "GET /owner/new",
            r#"<h1 id="entry-title" tabindex="-1">Add a sealed bottle</h1>"#,
            &[
                "/owner/christmas.css",
                "/owner/christmas.js",
                "/owner/collection.css",
                "/owner/draft-links.js",
                "/owner/history.js",
                "/owner/new.js",
            ],
        ),
        (
            "GET /owner/import",
            "<h1>Import CSV</h1>",
            &[
                "/owner/collection.css",
                "/owner/draft-links.js",
                "/owner/history.js",
                "/owner/import.js",
            ],
        ),
        (
            "GET /owner/print/0", // Fresh session, unchanged filters.
            "<h1>Printable catalog</h1>",
            &["/owner/history.js", "/owner/print.css"],
        ),
        (
            "GET /owner/dashboard",
            "<h1>Collection dashboard</h1>",
            &[
                "/owner/bottle-id.js",
                "/owner/collection.css",
                "/owner/history.js",
            ],
        ),
    ];
    for (route, heading, expected) in pages {
        assert_page_assets(&server, route, &cookie, heading, expected).await;
    }
}

async fn assert_page_assets(
    server: &Server,
    route: &str,
    headers: &str,
    heading: &str,
    expected: &[&str],
) {
    let page = server.send(route, headers, "", 200).await;
    assert!(page.contains(heading), "{route}");
    if route == "GET /owner/login" {
        assert!(page.contains("<title>Sign in to Caskhead</title>"));
        assert!(page.contains(r#"id="signin-file" type="file""#));
    }
    let urls = offline_assets::check(server, &page).await;
    assert_eq!(urls, expected, "asset URLs for {route}");
}
