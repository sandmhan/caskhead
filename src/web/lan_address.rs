//! Explicit endpoint and header allowlist for the plaintext HTTP phone listener.
//!
//! Address parsing does not establish interface ownership or trust. Entry writes
//! also require phone credentials and CSRF. Never use forwarded headers here.

use std::{
    fmt,
    net::{Ipv4Addr, SocketAddrV4},
};

const HTTP_PORT: u16 = 80;
const HTTP_PREFIX: &str = "http://";

/// One canonical RFC1918 IPv4 listener address and a nonzero TCP port.
/// For plain HTTP on port 80, both matchers accept the authority with or
/// without `:80`; the canonical formatters omit it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LanAddress {
    socket_addr: SocketAddrV4,
    host: String,
}

/// Reason the configured phone endpoint was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LanAddressError {
    /// The address is not a canonical dotted-decimal IPv4 literal.
    InvalidIpv4,
    /// The literal is outside the three RFC1918 ranges.
    NotPrivate,
    /// An explicit port is required; zero would select an ephemeral port.
    ZeroPort,
}

impl fmt::Display for LanAddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidIpv4 => "expected a canonical dotted-decimal IPv4 address",
            Self::NotPrivate => "phone listener address must be in an RFC1918 range",
            Self::ZeroPort => "phone listener port must be nonzero",
        })
    }
}

impl std::error::Error for LanAddressError {}

impl LanAddress {
    /// Validate bare IPv4 text and an explicit port, without resolving or binding.
    pub fn parse(ip: &str, port: u16) -> Result<Self, LanAddressError> {
        // Ipv4Addr's parser only accepts four decimal octets, without leading zeros.
        let ip: Ipv4Addr = ip.parse().map_err(|_| LanAddressError::InvalidIpv4)?;
        if !ip.is_private() {
            return Err(LanAddressError::NotPrivate);
        }
        if port == 0 {
            return Err(LanAddressError::ZeroPort);
        }
        let socket_addr = SocketAddrV4::new(ip, port);
        let host = if port == HTTP_PORT {
            ip.to_string()
        } else {
            socket_addr.to_string()
        };
        Ok(Self { socket_addr, host })
    }

    /// Configured bind address, including the port even when it is 80.
    pub fn socket_addr(&self) -> SocketAddrV4 {
        self.socket_addr
    }

    /// Canonical HTTP authority, omitting the port only when it is 80.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Canonical HTTP origin for this endpoint, without a trailing slash.
    pub fn origin(&self) -> String {
        format!("{HTTP_PREFIX}{}", self.host())
    }

    /// Check Host on every phone request. Pass all values of that field, not
    /// just the first: absent, repeated, and comma-joined values are refused.
    pub fn matches_host<'a>(&self, values: impl IntoIterator<Item = &'a [u8]>) -> bool {
        single_value(values).is_some_and(|value| self.matches_authority(value))
    }

    /// Check Origin on mutations, in addition to Host and other security
    /// controls. Pass all Origin field values; exactly one must match.
    pub fn matches_origin<'a>(&self, values: impl IntoIterator<Item = &'a [u8]>) -> bool {
        single_value(values)
            .and_then(|value| value.strip_prefix(HTTP_PREFIX.as_bytes()))
            .is_some_and(|authority| self.matches_authority(authority))
    }

    /// Final admission check for a phone-only entry write, never an owner route.
    /// Read the cookie and CSRF secret from this request only. Reject ambiguous
    /// headers before touching idle time. Serialize with revocation through the write.
    #[must_use]
    pub fn authorize_entry_write(
        &self,
        headers: &axum::http::HeaderMap,
        sessions: &mut crate::application::phone_credentials::PhoneSessions,
    ) -> bool {
        use super::phone_headers::{phone_csrf, phone_token};
        use crate::application::phone_credentials::PhoneAccess;

        self.matches_mutation(headers)
            && phone_token(headers).is_some_and(|token| {
                let csrf = phone_csrf(headers);
                sessions.authorize(
                    &token,
                    PhoneAccess::Write {
                        csrf: csrf.as_ref().map(|v| v.as_slice()),
                    },
                )
            })
    }

    pub(super) fn matches_mutation(&self, headers: &axum::http::HeaderMap) -> bool {
        use axum::http::{HeaderValue, header};

        self.matches_host(
            headers
                .get_all(header::HOST)
                .iter()
                .map(HeaderValue::as_bytes),
        ) && self.matches_origin(
            headers
                .get_all(header::ORIGIN)
                .iter()
                .map(HeaderValue::as_bytes),
        )
    }

    fn matches_authority(&self, value: &[u8]) -> bool {
        let host = self.host().as_bytes();
        // Explicit :80 identifies the same HTTP endpoint. Do not normalize
        // any other spelling, suffix, or port.
        value == host
            || (self.socket_addr.port() == HTTP_PORT && value.strip_suffix(b":80") == Some(host))
    }
}

fn single_value<'a>(values: impl IntoIterator<Item = &'a [u8]>) -> Option<&'a [u8]> {
    let mut values = values.into_iter();
    let first = values.next()?;
    values.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn accepts_exact_rfc1918_endpoints_and_rejects_adjacent_addresses() {
        for ip in [
            "10.0.0.0",
            "10.255.255.255",
            "172.16.0.0",
            "172.31.255.255",
            "192.168.0.0",
            "192.168.255.255",
        ] {
            let address = LanAddress::parse(ip, 65535).unwrap();
            assert_eq!(*address.socket_addr().ip(), ip.parse::<Ipv4Addr>().unwrap());
            assert_eq!(address.socket_addr().port(), 65535);
        }
        for ip in [
            "9.255.255.255",
            "11.0.0.0",
            "172.15.255.255",
            "172.32.0.0",
            "192.167.255.255",
            "192.169.0.0",
        ] {
            assert_eq!(
                LanAddress::parse(ip, 8080),
                Err(LanAddressError::NotPrivate),
                "{ip}"
            );
        }
    }

    #[test]
    fn rejects_other_addresses_and_zero_port() {
        for ip in [
            "0.0.0.0",
            "127.0.0.1",
            "8.8.8.8",
            "100.64.0.1",
            "169.254.1.1",
        ] {
            assert_eq!(
                LanAddress::parse(ip, 8080),
                Err(LanAddressError::NotPrivate),
                "{ip}"
            );
        }
        for ip in [
            "",
            "*",
            "localhost",
            "phone.local",
            "::",
            "::ffff:192.168.1.2",
            "192.168.1.2:8080",
            "192.168.1",
            "192.168.258",
            "192.168.1.256",
            "192.168.01.2",
            "192.168.1.002",
            "192.168.1.+2",
            "0xc0.168.1.2",
            "3232235778",
            "192.168.1.2.",
            " 192.168.1.2",
            "192.168.1.2\t",
        ] {
            assert_eq!(
                LanAddress::parse(ip, 8080),
                Err(LanAddressError::InvalidIpv4),
                "{ip:?}"
            );
        }
        assert_eq!(
            LanAddress::parse("192.168.1.2", 0),
            Err(LanAddressError::ZeroPort)
        );
        assert_eq!(
            LanAddress::parse("192.168.1.2", 1)
                .unwrap()
                .socket_addr()
                .port(),
            1
        );
    }

    #[test]
    fn entry_write_requires_one_host_one_origin_and_a_live_phone_with_csrf() {
        use crate::application::phone_credentials::PhoneSessions;
        use axum::http::{HeaderMap, HeaderValue, header};

        let endpoint = LanAddress::parse("192.168.1.2", 8080).unwrap();
        let mut sessions = PhoneSessions::default();
        let pin = sessions.challenge().unwrap();
        let peer = "192.168.1.3".parse().unwrap();
        let creds = sessions.redeem(peer, pin.digits()).unwrap();
        assert!(sessions.redeem(peer, pin.digits()).is_none());
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_static("192.168.1.2:8080"));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://192.168.1.2:8080"),
        );
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let token = hex(creds.token());
        let cookie = format!("caskhead_phone={token}");
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        let csrf = header::HeaderName::from_static("x-caskhead-csrf");
        headers.insert(&csrf, hex(creds.csrf()).parse().unwrap());
        for name in [header::HOST, header::ORIGIN, header::COOKIE, csrf.clone()] {
            let mut bad = headers.clone();
            let original = bad.remove(&name).unwrap();
            assert!(!endpoint.authorize_entry_write(&bad, &mut sessions));
            bad.insert(&name, HeaderValue::from_static("other.test"));
            assert!(!endpoint.authorize_entry_write(&bad, &mut sessions));
            bad.insert(&name, original.clone());
            bad.append(&name, original);
            assert!(!endpoint.authorize_entry_write(&bad, &mut sessions));
        }
        for invalid in [
            format!("caskhead_owner={token}"),
            format!("{cookie}; {cookie}"),
        ] {
            let mut bad = headers.clone();
            bad.insert(header::COOKIE, invalid.parse().unwrap());
            assert!(!endpoint.authorize_entry_write(&bad, &mut sessions));
        }
        let mut wrong = headers.clone();
        let mut altered = *creds.csrf();
        altered[0] ^= 1;
        wrong.insert(csrf, hex(&altered).parse().unwrap());
        assert!(!endpoint.authorize_entry_write(&wrong, &mut sessions));
        assert!(endpoint.authorize_entry_write(&headers, &mut sessions));
        sessions.revoke();
        assert!(!endpoint.authorize_entry_write(&headers, &mut sessions));
    }

    #[test]
    fn host_is_one_exact_authority() {
        let address = LanAddress::parse("192.168.1.2", 8080).unwrap();
        let host = address.host().as_bytes();
        assert_eq!(host, b"192.168.1.2:8080");
        assert!(address.matches_host([host]));
        assert!(!address.matches_host([]));
        assert!(!address.matches_host([host, host]));
        assert!(!address.matches_host([host, &b"other.test:8080"[..]]));
        for invalid in [
            "",
            "192.168.1.2",
            "192.168.1.2:80",
            "192.168.1.2:08080",
            "192.168.1.2:+8080",
            "192.168.1.2:8080,192.168.1.2:8080",
            "192.168.1.3:8080",
            "192.168.1.02:8080",
            "192.168.1.2.evil.test:8080",
            "192.168.1.2.:8080",
            "[::ffff:192.168.1.2]:8080",
            "http://192.168.1.2:8080",
            "192.168.1.2:8080/",
            " 192.168.1.2:8080",
            "192.168.1.2:8080\t",
        ] {
            assert!(!address.matches_host([invalid.as_bytes()]), "{invalid:?}");
        }
        assert!(!address.matches_host([&b"192.168.1.2:8080\xff"[..]]));
    }

    #[test]
    fn mutation_origin_is_one_http_origin_without_extra_components() {
        let address = LanAddress::parse("192.168.1.2", 8080).unwrap();
        let origin = address.origin();
        assert_eq!(origin, "http://192.168.1.2:8080");
        assert!(address.matches_origin([origin.as_bytes()]));
        assert!(!address.matches_origin([]));
        assert!(!address.matches_origin([origin.as_bytes(), origin.as_bytes()]));
        assert!(!address.matches_origin([origin.as_bytes(), &b"null"[..]]));
        for invalid in [
            "",
            "null",
            "192.168.1.2:8080",
            "https://192.168.1.2:8080",
            "HTTP://192.168.1.2:8080",
            "http://192.168.1.2",
            "http://192.168.1.2:80",
            "http://192.168.1.2:08080",
            "http://192.168.1.3:8080",
            "http://192.168.01.2:8080",
            "http://other.test:8080",
            "http://user@192.168.1.2:8080",
            "http://192.168.1.2:8080/",
            "http://192.168.1.2:8080?q=1",
            "http://192.168.1.2:8080#fragment",
            "http://192.168.1.2:8080, http://192.168.1.2:8080",
            "http://192.168.1.2:8080 http://192.168.1.2:8080",
            "http://192.168.1.2:8080 ",
        ] {
            assert!(!address.matches_origin([invalid.as_bytes()]), "{invalid:?}");
        }
        assert!(!address.matches_origin([&b"http://192.168.1.2:8080\xff"[..]]));
    }

    #[test]
    fn port_80_accepts_explicit_and_implicit_http_default_only() {
        let address = LanAddress::parse("10.1.2.3", 80).unwrap();
        assert_eq!(address.host(), "10.1.2.3");
        assert_eq!(address.origin(), "http://10.1.2.3");
        for authority in ["10.1.2.3", "10.1.2.3:80"] {
            assert!(address.matches_host([authority.as_bytes()]));
            assert!(address.matches_origin([format!("http://{authority}").as_bytes()]));
        }
        for authority in [
            "10.1.2.3:",
            "10.1.2.3:080",
            "10.1.2.3:443",
            "10.1.2.3:80:80",
            "10.1.2.4",
        ] {
            assert!(!address.matches_host([authority.as_bytes()]), "{authority}");
            assert!(
                !address.matches_origin([format!("http://{authority}").as_bytes()]),
                "{authority}"
            );
        }
        assert!(!address.matches_origin([&b"https://10.1.2.3"[..]]));
        assert!(!address.matches_host([&b"10.1.2.3"[..], &b"10.1.2.3:80"[..]]));
        assert!(!address.matches_origin([&b"http://10.1.2.3"[..], &b"http://10.1.2.3:80"[..]]));
    }
}
