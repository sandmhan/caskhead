//! PIN submission admission limits, independent of challenge state.

use std::collections::VecDeque;
use std::net::IpAddr;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(60);
const SOURCE_LIMIT: usize = 5;
const GLOBAL_LIMIT: usize = 20;

/// Process-local limiter: at most 5 admitted submissions per source and 20
/// globally in any sliding 60-second window. Share one instance across all
/// pairing challenges; do not reset it when a challenge changes.
#[derive(Default)]
pub struct PairingLimits {
    // One queue serves both limits and holds at most GLOBAL_LIMIT records,
    // even when every request comes from a new address.
    submissions: VecDeque<(Instant, IpAddr)>,
    last_seen: Option<Instant>,
}

impl PairingLimits {
    /// Check and charge both limits before validating a PIN. Use the transport
    /// peer IP, not a request header; IPv4-mapped IPv6 shares its IPv4 quota.
    /// Supply time in call order (sample after locking if shared). Entries
    /// expire at exactly 60 seconds. Denials, including for regressing times,
    /// do not use quota; admissions count regardless of the PIN outcome.
    #[must_use]
    pub fn admit(&mut self, peer: IpAddr, now: Instant) -> bool {
        if self.last_seen.is_some_and(|last| now < last) {
            return false;
        }
        self.last_seen = Some(now);

        while self
            .submissions
            .front()
            .is_some_and(|(submitted, _)| now.duration_since(*submitted) >= WINDOW)
        {
            self.submissions.pop_front();
        }

        let peer = peer.to_canonical();
        if self.submissions.len() >= GLOBAL_LIMIT
            || self
                .submissions
                .iter()
                .filter(|(_, source)| *source == peer)
                .count()
                >= SOURCE_LIMIT
        {
            return false;
        }
        self.submissions.push_back((now, peer));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::PairingLimits;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use std::time::{Duration, Instant};

    #[test]
    fn source_limit_reopens_one_slot_at_the_exact_cutoff() {
        let mut limits = PairingLimits::default();
        let start = Instant::now();
        let one_second = Duration::from_secs(1);
        let cutoff = start + Duration::from_secs(60);
        let peer = Ipv4Addr::new(192, 0, 2, 1).into();

        assert!(limits.admit(peer, start));
        for _ in 0..4 {
            assert!(limits.admit(peer, start + one_second));
        }
        assert!(!limits.admit(peer, cutoff - Duration::from_nanos(1)));
        assert!(limits.admit(peer, cutoff));
        assert!(!limits.admit(peer, cutoff));
        for _ in 0..4 {
            assert!(limits.admit(peer, cutoff + one_second));
        }
        assert!(!limits.admit(peer, cutoff + one_second));
    }

    #[test]
    fn mapped_ipv4_and_ipv4_share_quota_but_native_ipv6_does_not() {
        let mut limits = PairingLimits::default();
        let now = Instant::now();
        let v4 = Ipv4Addr::new(192, 0, 2, 1);
        let mapped = v4.to_ipv6_mapped().into();

        for peer in [v4.into(), mapped, v4.into(), mapped, v4.into()] {
            assert!(limits.admit(peer, now));
        }
        assert!(!limits.admit(mapped, now));
        assert!(!limits.admit(v4.into(), now));
        assert!(limits.admit(v4.to_ipv6_compatible().into(), now));
        assert!(limits.admit(Ipv6Addr::LOCALHOST.into(), now));
    }

    #[test]
    fn rotating_sources_share_one_sliding_global_quota() {
        let mut limits = PairingLimits::default();
        let start = Instant::now();
        let one_second = Duration::from_secs(1);
        let source = |host| IpAddr::V4(Ipv4Addr::new(198, 51, 100, host));
        let cutoff = start + Duration::from_secs(60);

        for _ in 0..5 {
            assert!(limits.admit(source(1), start));
        }
        for _ in 0..10 {
            assert!(!limits.admit(source(1), start));
        }
        for host in 2..=16 {
            assert!(limits.admit(source(host), start + one_second));
        }
        for _ in 0..10 {
            assert!(!limits.admit(source(17), cutoff - Duration::from_nanos(1)));
        }
        for _ in 0..5 {
            assert!(limits.admit(source(17), cutoff));
        }
        assert!(!limits.admit(source(18), cutoff));
        assert!(limits.admit(source(18), cutoff + one_second));
    }

    #[test]
    fn storage_stays_bounded_as_addresses_churn() {
        let mut limits = PairingLimits::default();
        let start = Instant::now();

        for window in 0..32 {
            let now = start + Duration::from_secs(60 * u64::from(window));
            for host in 1..=254 {
                let peer = Ipv6Addr::new(0x2001, 0xdb8, window, 0, 0, 0, 0, host).into();
                assert_eq!(limits.admit(peer, now), host <= 20);
                assert!(limits.submissions.len() <= 20);
            }
            assert_eq!(limits.submissions.len(), 20);
        }
        let after_idle = start + Duration::from_secs(3600);
        assert!(limits.admit(Ipv6Addr::LOCALHOST.into(), after_idle));
        assert_eq!(limits.submissions.len(), 1);
    }

    #[test]
    fn regressing_timestamp_is_denied_without_spending_quota() {
        let mut limits = PairingLimits::default();
        let start = Instant::now();
        let later = start + Duration::from_secs(1);
        let first = Ipv4Addr::new(192, 0, 2, 1).into();
        let second = Ipv4Addr::new(192, 0, 2, 2).into();

        for _ in 0..5 {
            assert!(limits.admit(first, start));
        }
        assert!(!limits.admit(first, later));
        assert!(!limits.admit(second, start));
        for _ in 0..5 {
            assert!(limits.admit(second, later));
        }
        assert!(!limits.admit(second, later));
    }
}
