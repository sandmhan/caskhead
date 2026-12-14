//! Parse phone credentials without authenticating a session or checking CSRF.

use axum::http::{HeaderMap, HeaderName, header};

/// Decode the only `caskhead_phone` cookie in a single, well-formed `Cookie` field.
/// Other cookie names, including the owner cookie, are not credentials here.
pub(super) fn phone_token(headers: &HeaderMap) -> Option<[u8; 32]> {
    let cookies = unique(headers, header::COOKIE)?;
    let mut token = None;
    for (index, pair) in cookies.split(';').enumerate() {
        // Allow space after a separator, never inside a name or raw value.
        let pair = if index == 0 {
            pair
        } else {
            pair.trim_start_matches(' ')
        };
        let (name, value) = cookie_pair(pair)?;
        if name == "caskhead_phone" {
            if token.is_some() {
                return None;
            }
            token = Some(decode_hex(value)?);
        }
    }
    token
}

/// Decode the single `X-Caskhead-Csrf` field independently of the cookie.
pub(super) fn phone_csrf(headers: &HeaderMap) -> Option<[u8; 32]> {
    decode_hex(unique(headers, HeaderName::from_static("x-caskhead-csrf"))?)
}

fn unique(headers: &HeaderMap, key: HeaderName) -> Option<&str> {
    let mut fields = headers.get_all(key).iter();
    let field = fields.next()?;
    if fields.next().is_some() {
        return None;
    }
    field.to_str().ok()
}

fn cookie_pair(pair: &str) -> Option<(&str, &str)> {
    let (name, value) = pair.split_once('=')?;
    let content = match value.strip_prefix('"') {
        Some(quoted) => quoted.strip_suffix('"')?,
        None => value,
    };
    // RFC 6265 cookie-name (HTTP token) and cookie-octet. Only validate quotes;
    // return the raw value so quoted phone credentials cannot be accepted.
    let valid_name = !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte));
    let valid_content = content
        .bytes()
        .all(|byte| matches!(byte, b'!' | b'#'..=b'+' | b'-'..=b':' | b'<'..=b'[' | b']'..=b'~'));
    (valid_name && valid_content).then_some((name, value))
}

fn decode_hex(value: &str) -> Option<[u8; 32]> {
    fn nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        }
    }

    let raw: &[u8; 64] = value.as_bytes().try_into().ok()?;
    let mut decoded = [0; 32];
    for (byte, &[high, low]) in decoded.iter_mut().zip(raw.as_chunks::<2>().0) {
        *byte = (nibble(high)? << 4) | nibble(low)?;
    }
    Some(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    const TOKEN_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    const CSRF: &str = "x-caskhead-csrf";

    fn with_cookie(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, value.parse().unwrap());
        headers
    }

    #[test]
    fn extracts_phone_credentials_without_losing_leading_zeros() {
        let mut headers = with_cookie(&format!(
            "caskhead_owner={}; marker=\"abc==\";caskhead_phone={TOKEN_HEX}; empty=",
            "ab".repeat(32),
        ));
        headers.insert(
            HeaderName::from_bytes(b"X-Caskhead-Csrf").unwrap(),
            "ab".repeat(32).parse().unwrap(),
        );
        assert_eq!(
            phone_token(&headers),
            Some(std::array::from_fn(|i| i as u8))
        );
        assert_eq!(phone_csrf(&headers), Some([0xab; 32]));
    }

    #[test]
    fn accessors_are_independent_and_owner_cookie_is_not_a_phone_token() {
        let mut headers = HeaderMap::new();
        assert!(phone_token(&headers).is_none());
        assert!(phone_csrf(&headers).is_none());

        headers = with_cookie(&format!("caskhead_phone={TOKEN_HEX}"));
        headers.insert(CSRF, HeaderValue::from_static("invalid"));
        assert!(phone_token(&headers).is_some());
        assert!(phone_csrf(&headers).is_none());

        headers = with_cookie(&format!("caskhead_owner={TOKEN_HEX}"));
        headers.insert(CSRF, HeaderValue::from_static(TOKEN_HEX));
        assert!(phone_token(&headers).is_none());
        assert!(phone_csrf(&headers).is_some());
    }

    #[test]
    fn rejects_repeated_headers_and_repeated_phone_cookie() {
        let cookie = format!("caskhead_phone={TOKEN_HEX}");
        let mut headers = with_cookie(&cookie);
        headers.append(header::COOKIE, HeaderValue::from_static("other=valid"));
        assert!(phone_token(&headers).is_none());

        let headers = with_cookie(&format!("{cookie}; other=valid; {cookie}"));
        assert!(phone_token(&headers).is_none());

        let mut headers = HeaderMap::new();
        headers.append(CSRF, HeaderValue::from_static(TOKEN_HEX));
        headers.append(CSRF, HeaderValue::from_static(TOKEN_HEX));
        assert!(phone_csrf(&headers).is_none());
    }

    #[test]
    fn rejects_malformed_or_ambiguous_cookie_pairs() {
        let cookie = format!("caskhead_phone={TOKEN_HEX}");
        for malformed in [
            format!("{cookie}, other=valid"),
            format!("other=one,two; {cookie}"),
            format!("other; {cookie}"),
            format!("{cookie}; caskhead_phone"),
            format!("{cookie};"),
            format!("other=valid;; {cookie}"),
            format!("=value; {cookie}"),
            format!("bad name=value; {cookie}"),
            format!("{cookie}; other=\"unclosed"),
            format!("other=\"has space\"; {cookie}"),
            format!("other=a\\b; {cookie}"),
            format!("caskhead_phone ={TOKEN_HEX}"),
            format!("CASKHEAD_PHONE={TOKEN_HEX}"),
            format!("{cookie}; caskhead_phone ={TOKEN_HEX}"),
            format!("{cookie}; other=bad\tvalue"),
        ] {
            assert!(
                phone_token(&with_cookie(&malformed)).is_none(),
                "{malformed}"
            );
        }
        let mut headers = with_cookie(&cookie);
        let malformed = format!("{cookie}; other=").into_bytes();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_bytes(&[malformed.as_slice(), &[0xff]].concat()).unwrap(),
        );
        assert!(phone_token(&headers).is_none());
    }

    #[test]
    fn both_credentials_require_exact_raw_lowercase_hex() {
        for malformed in [
            String::new(),
            "0".repeat(63),
            "0".repeat(65),
            TOKEN_HEX.to_ascii_uppercase(),
            format!("{}g", &TOKEN_HEX[..63]),
            format!(" {TOKEN_HEX}"),
            format!("{TOKEN_HEX} "),
            format!("\"{TOKEN_HEX}\""),
            format!("%30{}", &TOKEN_HEX[3..]),
            format!("{TOKEN_HEX},{TOKEN_HEX}"),
        ] {
            let mut headers = with_cookie(&format!("caskhead_phone={malformed}"));
            headers.insert(CSRF, malformed.parse().unwrap());
            assert!(phone_token(&headers).is_none(), "{malformed}");
            assert!(phone_csrf(&headers).is_none(), "{malformed}");
        }
        let mut headers = HeaderMap::new();
        let mut opaque = [b'0'; 64];
        opaque[63] = 0xff;
        headers.insert(CSRF, HeaderValue::from_bytes(&opaque).unwrap());
        assert!(phone_csrf(&headers).is_none());
    }
}
