//! Successful phone credential delivery over direct HTTP.

use crate::application::phone_credentials::PhoneCredentials;
use axum::{
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};

/// Consume newly redeemed phone credentials and return the direct HTTP reply.
/// The bearer token goes only in a host-only session cookie; the independent
/// CSRF secret goes only in the plain-text body. Do not log this response.
/// This is for plaintext HTTP only; serving over TLS would require `Secure`.
pub(super) fn pairing_response(credentials: PhoneCredentials) -> Response {
    const PREFIX: &str = "caskhead_phone=";
    const ATTRS: &str = "; Path=/; HttpOnly; SameSite=Strict";

    let mut cookie = String::with_capacity(PREFIX.len() + 64 + ATTRS.len());
    cookie.push_str(PREFIX);
    push_hex(&mut cookie, credentials.token());
    cookie.push_str(ATTRS);

    let response = match HeaderValue::try_from(cookie) {
        Ok(mut cookie) => {
            cookie.set_sensitive(true);
            let mut csrf = String::with_capacity(64);
            push_hex(&mut csrf, credentials.csrf());
            ([(header::SET_COOKIE, cookie)], csrf).into_response()
        }
        // Fixed ASCII attributes and hex always form a valid header; fail
        // closed without delivering either credential if that ever changes.
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };

    protect(response)
}

pub(super) fn refusal(status: StatusCode) -> Response {
    protect(status.into_response())
}

pub(super) fn protect(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; frame-ancestors 'none'; form-action 'none'; base-uri 'none'",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

fn push_hex(output: &mut String, secret: &[u8; 32]) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    for &byte in secret {
        output.push(char::from(DIGITS[usize::from(byte >> 4)]));
        output.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
}

#[cfg(test)]
mod tests {
    use super::pairing_response;
    use crate::application::phone_credentials::{PhoneAccess, PhoneCredentials, PhoneSessions};
    use axum::{
        body::to_bytes,
        http::{StatusCode, header},
    };

    fn redeem() -> (PhoneSessions, PhoneCredentials) {
        let mut sessions = PhoneSessions::default();
        let pin = sessions.challenge().unwrap();
        let credentials = sessions
            .redeem("192.0.2.1".parse().unwrap(), pin.digits())
            .unwrap();
        (sessions, credentials)
    }

    fn decode_lower_hex(encoded: &str) -> [u8; 32] {
        assert_eq!(encoded.len(), 64);
        assert!(
            encoded
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        );
        std::array::from_fn(|i| u8::from_str_radix(&encoded[2 * i..2 * i + 2], 16).unwrap())
    }

    #[tokio::test]
    async fn redeemed_credentials_are_delivered_in_separate_channels() {
        let (mut sessions, credentials) = redeem();
        let response = pairing_response(credentials);
        assert_eq!(response.status(), StatusCode::OK);

        let mut cookies = response.headers().get_all(header::SET_COOKIE).iter();
        let cookie = cookies.next().expect("missing phone cookie");
        assert!(cookies.next().is_none());
        assert!(cookie.is_sensitive());
        let mut parts = cookie.to_str().unwrap().split(';');
        let token = parts
            .next()
            .unwrap()
            .strip_prefix("caskhead_phone=")
            .unwrap();
        let token = decode_lower_hex(token);
        // No Domain, Max-Age, Expires or Secure on this direct-HTTP session cookie.
        let mut attrs: Vec<_> = parts.map(str::trim).collect();
        attrs.sort_unstable();
        assert!(attrs == ["HttpOnly", "Path=/", "SameSite=Strict"]);

        let body = to_bytes(response.into_body(), 64).await.unwrap();
        let csrf = decode_lower_hex(std::str::from_utf8(&body).unwrap());
        assert!(sessions.check(&token, PhoneAccess::Read));
        assert!(!sessions.check(&csrf, PhoneAccess::Read));
        assert!(!sessions.check(&token, PhoneAccess::Write { csrf: Some(&token) }));
        assert!(sessions.authorize(&token, PhoneAccess::Write { csrf: Some(&csrf) }));
    }

    #[test]
    fn credential_response_has_restrictive_headers_and_no_cors() {
        let (_, credentials) = redeem();
        let response = pairing_response(credentials);
        let headers = response.headers();
        for (name, expected) in [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; frame-ancestors 'none'; form-action 'none'; base-uri 'none'",
            ),
        ] {
            assert!(
                headers.get(&name).is_some_and(|value| value == expected),
                "wrong or missing {name}"
            );
        }
        assert!(
            headers
                .keys()
                .all(|name| !name.as_str().starts_with("access-control-"))
        );
        assert!(!headers.contains_key(header::LOCATION));
    }
}
