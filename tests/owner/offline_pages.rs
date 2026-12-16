//! Loopback asset delivery for the desktop owner pages (N01, #18 and #7).
use super::{Server, offline_assets};

#[tokio::test]
async fn desktop_pages_serve_their_local_assets() {
    let server = Server::start().await;
    assert_page_assets(
        &server,
        "GET /owner/login",
        "",
        "Sign in",
        &["/owner/collection.css", "/owner/form.js"],
    )
    .await;

    let cookie = server.login().await;
    let pages: [(&str, &str, &[&str]); 5] = [
        (
            "GET /owner",
            "Signed in to Caskhead",
            &[
                "/owner/backup.js",
                "/owner/collection.css",
                "/owner/form.js",
                "/owner/history.js",
            ],
        ),
        (
            "GET /owner/new",
            "Add a sealed bottle",
            &[
                "/owner/collection.css",
                "/owner/history.js",
                "/owner/new.js",
            ],
        ),
        (
            "GET /owner/import",
            "Import CSV",
            &[
                "/owner/collection.css",
                "/owner/history.js",
                "/owner/import.js",
            ],
        ),
        (
            "GET /owner/print/0", // Fresh session, unchanged filters.
            "Printable catalog",
            &["/owner/history.js", "/owner/print.css"],
        ),
        (
            "GET /owner/dashboard",
            "Collection dashboard",
            &["/owner/collection.css", "/owner/history.js"],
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
    assert!(page.contains(&format!("<h1>{heading}</h1>")), "{route}");
    if route == "GET /owner/login" {
        assert!(page.contains("<title>Sign in to Caskhead</title>"));
        assert!(page.contains(r#"id="signin-file" type="file""#));
    }
    let urls = offline_assets::check(server, &page).await;
    assert_eq!(urls, expected, "asset URLs for {route}");
}
