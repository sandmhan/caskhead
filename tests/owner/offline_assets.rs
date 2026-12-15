//! Direct script and stylesheet declarations in the native owner templates.
//! Browser observations cover runtime requests separately.
use super::Server;

fn local_asset(url: &str, suffix: &str) -> bool {
    url.strip_prefix("/owner/")
        .and_then(|file| file.strip_suffix(suffix))
        .is_some_and(|name| {
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

pub(super) async fn check(server: &Server, page: &str) -> Vec<String> {
    let (headers, html) = page.split_once("\r\n\r\n").unwrap();
    assert!(headers.contains("content-type: text/html"));
    let mut assets = Vec::new();
    // Match the templates' double-quoted attributes, not arbitrary HTML.
    for element in html.split('<').skip(1) {
        let tag = element.split_once('>').unwrap().0;
        let mut fields = tag.split_ascii_whitespace();
        let (attribute, suffix, mime) = match fields.next() {
            Some("script") => ("src=\"", ".js", "text/javascript"),
            Some("link") => ("href=\"", ".css", "text/css"),
            _ => continue,
        };
        let path = fields
            .find_map(|field| field.strip_prefix(attribute))
            .and_then(|value| value.strip_suffix('"'))
            .expect("expected a quoted asset path");
        assert!(local_asset(path, suffix), "unexpected asset reference");
        let response = server.send(&format!("GET {path}"), "", "", 200).await;
        let (headers, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(headers.lines().any(|line| {
            line.strip_prefix("content-type: ")
                .is_some_and(|value| value.split(';').next() == Some(mime))
        }));
        assert!(!body.trim().is_empty());
        assets.push(path.to_owned());
    }
    assets.sort_unstable();
    assets
}

#[test]
fn rejects_remote_and_noncanonical_asset_paths() {
    for url in [
        "https://example.invalid/page.js",
        "//example.invalid/page.js",
        "/owner/../page.js",
        "/owner/page.js?query",
        "/owner/page.css",
    ] {
        assert!(!local_asset(url, ".js"));
    }
    assert!(local_asset("/owner/tasting-history.js", ".js"));
    assert!(local_asset("/owner/collection.css", ".css"));
}
