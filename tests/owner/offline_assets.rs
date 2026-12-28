//! Direct script, stylesheet and installation links in the native owner templates.
//! Browser observations cover runtime requests separately.
use super::Server;

fn local_asset(url: &str, suffix: &str) -> bool {
    url.strip_prefix("/owner/")
        .and_then(|file| file.strip_suffix(suffix))
        .is_some_and(|name| {
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

// Match the templates' double-quoted attributes, not arbitrary HTML.
fn asset_reference(tag: &str) -> Option<(&str, &str)> {
    match tag {
        r#"link rel="manifest" href="/owner/app.webmanifest""# => {
            return Some(("/owner/app.webmanifest", "application/manifest+json"));
        }
        r#"link rel="apple-touch-icon" href="/owner/icon-180.png""# => {
            return Some(("/owner/icon-180.png", "image/png"));
        }
        _ => {}
    }
    let mut fields = tag.split_ascii_whitespace();
    let (attribute, suffix, mime) = match fields.next() {
        Some("script") => ("src=\"", ".js", "text/javascript"),
        Some("link") => {
            assert_eq!(
                fields.clone().find(|field| field.starts_with("rel=")),
                Some(r#"rel="stylesheet""#),
                "expected a stylesheet link"
            );
            ("href=\"", ".css", "text/css")
        }
        _ => return None,
    };
    let path = fields
        .find_map(|field| field.strip_prefix(attribute))
        .and_then(|value| value.strip_suffix('"'))
        .expect("expected a quoted asset path");
    assert!(local_asset(path, suffix), "unexpected asset reference");
    Some((path, mime))
}

pub(super) async fn check(server: &Server, page: &str) -> Vec<String> {
    let (headers, html) = page.split_once("\r\n\r\n").unwrap();
    assert!(headers.contains("content-type: text/html"));
    let mut assets = Vec::new();
    for element in html.split('<').skip(1) {
        let tag = element.split_once('>').unwrap().0;
        let Some((path, mime)) = asset_reference(tag) else {
            continue;
        };
        // The loopback helper decodes UTF-8. tests/pwa.rs verifies binary GET bodies.
        let method = if mime == "image/png" { "HEAD" } else { "GET" };
        let response = server.send(&format!("{method} {path}"), "", "", 200).await;
        let (headers, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(headers.lines().any(|line| {
            line.strip_prefix("content-type: ")
                .is_some_and(|value| value.split(';').next() == Some(mime))
        }));
        if method == "HEAD" {
            assert!(body.is_empty());
            let size = include_bytes!("../../src/web/pwa/icon-180.png").len();
            let expected = format!("content-length: {size}");
            assert!(headers.lines().any(|h| h == expected));
        } else {
            assert!(!body.trim().is_empty());
        }
        assets.push(path.to_owned());
    }
    assets.sort_unstable();
    assets
}

#[test]
fn identifies_template_script_and_stylesheet_dependencies() {
    assert_eq!(
        asset_reference(r#"script type="module" src="/owner/new.js""#),
        Some(("/owner/new.js", "text/javascript"))
    );
    assert_eq!(
        asset_reference(r#"link rel="stylesheet" href="/owner/collection.css""#),
        Some(("/owner/collection.css", "text/css"))
    );
}

#[test]
#[should_panic(expected = "expected a stylesheet link")]
fn non_stylesheet_link_is_not_a_stylesheet_dependency() {
    asset_reference(r#"link rel="canonical" href="/owner/collection.css""#);
}

#[test]
#[should_panic(expected = "expected a stylesheet link")]
fn rejects_remote_installation_metadata() {
    asset_reference(r#"link rel="manifest" href="https://example.invalid/app.webmanifest""#);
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
