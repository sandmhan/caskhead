/// Check up to 16 manual references of 1–2048 UTF-8 bytes each.
/// The caller keeps the text and order unchanged. This is not URL safety
/// validation: references are inert user text, not for fetching, resolving,
/// or rendering as links. Failures identify only the `links` field.
pub(super) fn validate(links: &[String]) -> Result<(), &'static str> {
    if links.len() > 16 {
        return Err("links");
    }
    for link in links {
        if link.len() > 2048 || link.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("links");
        }
        // Requiring the prefix and a nonempty authority also rules out blanks.
        let Some(rest) = link
            .strip_prefix("http://")
            .or_else(|| link.strip_prefix("https://"))
        else {
            return Err("links");
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        // Do not treat a backslash as an alternative authority boundary.
        if authority.is_empty() || authority.contains(['@', '\\']) {
            return Err("links");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate;

    #[test]
    fn accepts_empty_list_and_caps_count_at_sixteen() {
        assert_eq!(validate(&[]), Ok(()));
        let mut links = vec!["http://example.test".to_owned(); 16];
        assert_eq!(validate(&links), Ok(()));
        links.push("https://example.test/other".into());
        assert_eq!(validate(&links), Err("links"));
    }

    #[test]
    fn caps_each_reference_at_2048_utf8_bytes() {
        let mut link = format!("https://example.test/ab{}", "é".repeat(1012));
        assert_eq!(link.len(), 2047);
        assert_eq!(validate(std::slice::from_ref(&link)), Ok(()));
        link.push('x');
        assert_eq!(link.len(), 2048);
        assert_eq!(validate(std::slice::from_ref(&link)), Ok(()));
        link.push('x');
        assert_eq!(link.len(), 2049);
        assert_eq!(validate(&[link]), Err("links"));
    }

    #[test]
    fn rejects_blank_whitespace_and_control_characters() {
        for link in [
            "",
            " \t\u{2003}",
            " https://example.test",
            "https://example.test ",
            "https://example.test/a b",
            "https://example.test/a\u{00a0}b",
            "https://example.test/\titem",
            "https://example.test/#\nitem",
            "https://example.test/\0",
            "https://example.test/\u{007f}",
            "https://example.test/\u{009f}",
        ] {
            assert_eq!(validate(&[link.into()]), Err("links"), "{link:?}");
        }
    }

    #[test]
    fn requires_http_scheme_and_nonempty_authority_without_credentials() {
        for link in [
            "example.test",
            "//example.test",
            "https:example.test",
            "ftp://example.test",
            "HTTP://example.test",
            "http://",
            "https:///item",
            "https://?item",
            "https://#item",
            "https://\\item",
            "https://user@example.test/item",
            "https://user:password@example.test?item",
            "https://@example.test#item",
        ] {
            let links = ["https://example.test/accepted".into(), link.into()];
            assert_eq!(validate(&links), Err("links"), "{link:?}");
        }
    }

    #[test]
    fn accepts_inert_text_without_normalizing_or_reordering() {
        let links = [
            "https://EXAMPLE.test:8443/é/@tag?q=a%20b@c#@fragment".to_owned(),
            "http://[::1]:8080".to_owned(),
            "https://example.test?user=a@b".to_owned(),
            "https://example.test#@fragment".to_owned(),
            "https://EXAMPLE.test:8443/é/@tag?q=a%20b@c#@fragment".to_owned(),
        ];
        let original = links.clone();
        assert_eq!(validate(&links), Ok(()));
        assert_eq!(links, original);
    }
}
