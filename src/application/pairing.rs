//! Single-owner phone pairing gate. No network listener or request authorization.

pub use crate::domain::pairing_policy::{SessionPolicy, SessionRejection};
use crate::domain::{
    pairing_limits::PairingLimits,
    pairing_policy::{PinChallenge, PinRejection},
};
use std::{net::IpAddr, time::Instant};

/// One eight-digit PIN for display only to the authenticated desktop owner.
/// Never log the digits, persist them or include them in a link or QR code.
pub struct PairingPin([u8; 8]);

impl PairingPin {
    /// ASCII digits, including leading zeros.
    pub fn digits(&self) -> &[u8; 8] {
        &self.0
    }
}

/// Share one gate across all peers for the server lifetime. Serialize PIN
/// issuance, cancellation and submissions under the same lock. Discard on shutdown.
#[derive(Default)]
pub struct PhonePairing {
    limits: PairingLimits,
    current: Option<([u8; 8], PinChallenge)>,
}

impl PhonePairing {
    /// Invalidate any old challenge before generating a new one, even if the
    /// operating system cannot supply randomness. Only for an authorized owner.
    pub fn issue(&mut self) -> Result<PairingPin, getrandom::Error> {
        self.cancel();
        let mut digits = [0; 8];
        // Exactly 42 full ranges of 100,000,000 fit in u32. Reject the
        // incomplete range rather than favoring smaller PINs.
        let mut value = getrandom::u32()?;
        while value >= 4_200_000_000 {
            value = getrandom::u32()?;
        }
        for digit in digits.iter_mut().rev() {
            *digit = b'0' + (value % 10) as u8;
            value /= 10;
        }
        self.replace(digits, Instant::now());
        Ok(PairingPin(digits))
    }

    /// Invalidate the pending PIN without resetting per-peer or global limits.
    /// If no PIN is pending, do nothing. Call only for the authenticated owner.
    pub fn cancel(&mut self) {
        self.current = None;
    }

    fn replace(&mut self, digits: [u8; 8], now: Instant) {
        self.current = Some((digits, PinChallenge::new(now)));
    }

    /// Admit a submission from the transport peer, never a forwarded header.
    /// All denials are indistinguishable to the caller. The returned timers
    /// are not credentials and do not grant owner or phone access on their own.
    pub fn redeem(&mut self, peer: IpAddr, supplied: &[u8]) -> Option<SessionPolicy> {
        self.redeem_at(peer, supplied, Instant::now())
    }

    fn redeem_at(&mut self, peer: IpAddr, supplied: &[u8], now: Instant) -> Option<SessionPolicy> {
        // Charge attempts even between challenges, before inspecting any PIN.
        if !self.limits.admit(peer, now) {
            return None;
        }
        let (expected, challenge) = self.current.as_mut()?;
        match challenge.redeem(now, constant_time_eq::constant_time_eq(expected, supplied)) {
            Ok(()) => {
                self.current = None;
                Some(SessionPolicy::new(now))
            }
            Err(PinRejection::Mismatch) => None,
            Err(_) => {
                self.current = None;
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::Ipv4Addr, time::Duration};

    const FIRST: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));
    const SECOND: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 2));

    #[test]
    fn issued_pin_can_start_only_one_revocable_session_policy() {
        let mut pairing = PhonePairing::default();
        let pin = pairing.issue().unwrap();
        assert!(pin.digits().iter().all(u8::is_ascii_digit));
        let mut session = pairing.redeem(FIRST, pin.digits()).unwrap();
        assert!(pairing.redeem(SECOND, pin.digits()).is_none());
        session.record_activity(Instant::now()).unwrap();
        session.revoke();
        assert_eq!(
            session.check(Instant::now()),
            Err(SessionRejection::Revoked)
        );
    }

    #[test]
    fn replacement_invalidates_previous_code_but_not_source_quota() {
        let now = Instant::now();
        let mut pairing = PhonePairing::default();
        pairing.replace(*b"12345678", now);
        pairing.replace(*b"00123456", now);
        assert!(pairing.redeem_at(FIRST, b"12345678", now).is_none());
        for _ in 0..4 {
            assert!(pairing.redeem_at(FIRST, b"malformed", now).is_none());
        }
        assert!(pairing.redeem_at(SECOND, b"00123456", now).is_none());
        pairing.replace(*b"01234567", now);
        assert!(pairing.redeem_at(FIRST, b"01234567", now).is_none());
        assert!(pairing.redeem_at(SECOND, b"01234567", now).is_some());
    }

    #[test]
    fn cancel_invalidates_pending_pin_and_is_idempotent() {
        let now = Instant::now();
        let mut pairing = PhonePairing::default();
        pairing.cancel();
        pairing.replace(*b"12345678", now);
        pairing.cancel();
        assert!(pairing.redeem_at(FIRST, b"12345678", now).is_none());
        pairing.cancel();
        assert!(pairing.redeem_at(SECOND, b"12345678", now).is_none());

        let later = now + Duration::from_secs(1);
        pairing.replace(*b"00123456", later);
        assert!(pairing.redeem_at(FIRST, b"00123456", later).is_some());
    }

    #[test]
    fn per_peer_quota_survives_cancel_and_replacement() {
        let now = Instant::now();
        let mut pairing = PhonePairing::default();
        pairing.replace(*b"12345678", now);
        for _ in 0..4 {
            assert!(pairing.redeem_at(FIRST, b"00000000", now).is_none());
        }
        pairing.cancel();
        // Even an attempt with no pending challenge uses the peer's last slot.
        assert!(pairing.redeem_at(FIRST, b"12345678", now).is_none());
        pairing.replace(*b"00123456", now);
        assert!(pairing.redeem_at(FIRST, b"00123456", now).is_none());
        assert!(pairing.redeem_at(SECOND, b"00123456", now).is_some());
    }

    #[test]
    fn global_quota_survives_cancel_and_replacement_until_window_expires() {
        let now = Instant::now();
        let mut pairing = PhonePairing::default();
        let source = |n| IpAddr::V4(Ipv4Addr::new(192, 0, 2, n));
        for n in 1..=19 {
            assert!(pairing.redeem_at(source(n), b"00000000", now).is_none());
        }
        pairing.replace(*b"12345678", now);
        assert!(pairing.redeem_at(source(20), b"00000000", now).is_none());
        pairing.cancel();
        pairing.replace(*b"00123456", now);

        let cutoff = now + Duration::from_secs(60);
        let before = cutoff - Duration::from_nanos(1);
        assert!(pairing.redeem_at(source(21), b"00123456", before).is_none());
        assert!(pairing.redeem_at(source(21), b"00123456", cutoff).is_some());
    }

    #[test]
    fn global_limit_counts_success_and_missing_challenges() {
        let now = Instant::now();
        let mut pairing = PhonePairing::default();
        let source = |n| IpAddr::V4(Ipv4Addr::new(192, 0, 2, n));
        for n in 1..=10 {
            pairing.replace(*b"00000000", now);
            assert!(pairing.redeem_at(source(n), b"00000000", now).is_some());
            assert!(pairing.redeem_at(source(n), b"00000000", now).is_none());
        }
        pairing.replace(*b"99999999", now);
        assert!(pairing.redeem_at(source(11), b"99999999", now).is_none());
        let later = now + Duration::from_secs(60);
        assert!(pairing.redeem_at(source(11), b"99999999", later).is_some());
        assert!(pairing.redeem_at(source(12), b"99999999", later).is_none());
    }
}
