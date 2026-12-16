//! Ephemeral credentials for one paired phone. No owner or transport authority.

use crate::application::pairing::{PairingPin, PhonePairing, SessionPolicy};
use constant_time_eq::constant_time_eq;
use sha2::{Digest, Sha256};
use std::{net::IpAddr, time::Instant};

const SECRET_LEN: usize = 32;

/// Raw secrets returned only at issuance, for delivery to the paired phone.
/// Do not log, persist, or put either secret in a URL.
pub struct PhoneCredentials {
    token: [u8; SECRET_LEN],
    csrf: [u8; SECRET_LEN],
}

impl PhoneCredentials {
    /// The 32-byte bearer token. Keep it separate from owner credentials.
    pub fn token(&self) -> &[u8; SECRET_LEN] {
        &self.token
    }

    /// The independent 32-byte secret required in addition to the token on writes.
    pub fn csrf(&self) -> &[u8; SECRET_LEN] {
        &self.csrf
    }
}

/// Credential requirements for an operation already scoped to phone entry.
#[derive(Clone, Copy)]
pub enum PhoneAccess<'a> {
    /// An allowed phone read; only the bearer token is required.
    Read,
    /// A phone write; missing CSRF is a denial, never read access.
    Write {
        /// The decoded CSRF secret, if supplied.
        csrf: Option<&'a [u8]>,
    },
}

/// Keep one slot for the server lifetime and discard it on shutdown. Serialize
/// redemption, issuance, access checks and owner revocation so a delayed
/// redemption cannot issue credentials after a newer pairing or revocation.
#[derive(Default)]
pub struct PhoneSessions {
    pairing: PhonePairing,
    current: Option<PhoneSession>,
}

struct PhoneSession {
    policy: SessionPolicy,
    token_digest: [u8; SECRET_LEN],
    csrf_digest: [u8; SECRET_LEN],
}

impl PhoneSessions {
    #[cfg(test)]
    pub(crate) fn observe_idle_expiry(&mut self) {
        use crate::application::pairing::SessionRejection;

        // Expiry is terminal. Leave the original credentials in place so the
        // entry handler must reject a matching but expired session.
        let session = self.current.as_mut().expect("paired phone");
        let later = Instant::now() + std::time::Duration::from_secs(30 * 60);
        assert_eq!(
            session.policy.check(later),
            Err(SessionRejection::IdleExpired)
        );
    }

    /// Issue a replacement PIN for the authenticated owner to display. This does
    /// not displace an active phone until the new PIN is successfully redeemed.
    pub fn challenge(&mut self) -> Result<PairingPin, getrandom::Error> {
        self.pairing.issue()
    }

    /// Redeem a PIN from the transport peer and issue credentials in one step.
    /// Invalid submissions leave the active session alone. Successful redemption
    /// invalidates the old session even if issuing new credentials fails.
    pub fn redeem(&mut self, peer: IpAddr, pin: &[u8]) -> Option<PhoneCredentials> {
        let policy = self.pairing.redeem(peer, pin)?;
        self.issue_at(policy, Instant::now(), |bytes| getrandom::fill(bytes).ok())
    }

    fn issue_at(
        &mut self,
        mut policy: SessionPolicy,
        now: Instant,
        mut fill: impl FnMut(&mut [u8]) -> Option<()>,
    ) -> Option<PhoneCredentials> {
        self.revoke();
        policy.check(now).ok()?;
        let mut token = [0; SECRET_LEN];
        let mut csrf = [0; SECRET_LEN];
        fill(&mut token)?;
        fill(&mut csrf)?;
        self.current = Some(PhoneSession {
            policy,
            token_digest: digest(&token),
            csrf_digest: digest(&csrf),
        });
        Some(PhoneCredentials { token, csrf })
    }

    /// Cancel any pending PIN and drop the current phone session. Preserve quotas.
    /// The caller must first authorize the owner independently.
    pub fn revoke(&mut self) {
        self.pairing.cancel();
        self.current = None;
    }

    /// Check the credentials and liveness without extending the idle deadline.
    /// Expects raw decoded bytes, not a transport encoding.
    pub fn check(&mut self, token: &[u8], access: PhoneAccess<'_>) -> bool {
        self.check_at(token, access, Instant::now())
    }

    fn check_at(&mut self, token: &[u8], access: PhoneAccess<'_>, now: Instant) -> bool {
        self.verified_policy(token, access)
            .is_some_and(|policy| policy.check(now).is_ok())
    }

    /// Admit an allowed phone entry operation and refresh idle time only on success.
    /// First apply the caller's route, scope and other admission checks. A `true`
    /// result never grants authority for an owner operation.
    pub fn authorize(&mut self, token: &[u8], access: PhoneAccess<'_>) -> bool {
        self.authorize_at(token, access, Instant::now())
    }

    fn authorize_at(&mut self, token: &[u8], access: PhoneAccess<'_>, now: Instant) -> bool {
        self.verified_policy(token, access)
            .is_some_and(|policy| policy.record_activity(now).is_ok())
    }

    fn verified_policy(
        &mut self,
        token: &[u8],
        access: PhoneAccess<'_>,
    ) -> Option<&mut SessionPolicy> {
        let session = self.current.as_mut()?;
        if !matches_digest(token, &session.token_digest) {
            return None;
        }
        if let PhoneAccess::Write { csrf } = access
            && !matches_digest(csrf?, &session.csrf_digest)
        {
            return None;
        }
        Some(&mut session.policy)
    }
}

fn digest(secret: &[u8; SECRET_LEN]) -> [u8; SECRET_LEN] {
    Sha256::digest(secret).into()
}

fn matches_digest(supplied: &[u8], expected: &[u8; SECRET_LEN]) -> bool {
    // Reject malformed lengths before hashing untrusted input. Compare only
    // fixed-width digests; neither raw secret is retained in the session slot.
    <&[u8; SECRET_LEN]>::try_from(supplied)
        .is_ok_and(|secret| constant_time_eq(&digest(secret), expected))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn issue_at(sessions: &mut PhoneSessions, now: Instant, seed: u8) -> PhoneCredentials {
        let mut next = seed;
        sessions
            .issue_at(SessionPolicy::new(now), now, |bytes| {
                bytes.fill(next);
                next += 1;
                Some(())
            })
            .unwrap()
    }

    #[test]
    fn redeemed_pin_can_issue_credentials_for_phone_entry() {
        let mut sessions = PhoneSessions::default();
        let pin = sessions.challenge().unwrap();
        let creds = sessions
            .redeem("192.0.2.1".parse().unwrap(), pin.digits())
            .unwrap();
        assert!(sessions.check(creds.token(), PhoneAccess::Read));
        assert!(sessions.authorize(
            creds.token(),
            PhoneAccess::Write {
                csrf: Some(creds.csrf()),
            },
        ));
    }

    #[test]
    fn owner_revocation_cancels_both_access_and_pending_pairing() {
        let peer = "192.0.2.1".parse().unwrap();
        let mut sessions = PhoneSessions::default();
        let pin = sessions.challenge().unwrap();
        let active = sessions.redeem(peer, pin.digits()).unwrap();
        let pending = sessions.challenge().unwrap();
        assert!(sessions.redeem(peer, b"invalid").is_none());
        assert!(sessions.check(active.token(), PhoneAccess::Read));

        sessions.revoke();
        sessions.revoke();
        assert!(!sessions.check(active.token(), PhoneAccess::Read));
        assert!(sessions.redeem(peer, pending.digits()).is_none());

        let fresh = sessions.challenge().unwrap();
        let replacement = sessions.redeem(peer, fresh.digits()).unwrap();
        assert!(sessions.check(replacement.token(), PhoneAccess::Read));
        assert!(!sessions.check(active.token(), PhoneAccess::Read));
    }

    #[test]
    fn only_the_current_token_allows_phone_reads() {
        let now = Instant::now();
        let mut sessions = PhoneSessions::default();
        let first = issue_at(&mut sessions, now, 1);
        assert!(sessions.authorize_at(first.token(), PhoneAccess::Read, now));
        assert!(!sessions.authorize_at(&[0; 32], PhoneAccess::Read, now));
        assert!(!sessions.authorize_at(&first.token()[..31], PhoneAccess::Read, now));
        assert!(!sessions.authorize_at(first.csrf(), PhoneAccess::Read, now));

        let second = issue_at(&mut sessions, now, 3);
        assert!(!sessions.authorize_at(first.token(), PhoneAccess::Read, now));
        assert!(sessions.authorize_at(second.token(), PhoneAccess::Read, now));
    }

    #[test]
    fn writes_require_both_the_token_and_its_own_csrf_secret() {
        let now = Instant::now();
        let mut sessions = PhoneSessions::default();
        let old = issue_at(&mut sessions, now, 1);
        let current = issue_at(&mut sessions, now, 3);
        let write = |csrf| PhoneAccess::Write { csrf };
        assert!(!sessions.authorize_at(current.token(), write(None), now));
        assert!(!sessions.authorize_at(current.token(), write(Some(current.token())), now));
        assert!(!sessions.authorize_at(current.token(), write(Some(old.csrf())), now));
        assert!(!sessions.authorize_at(old.token(), write(Some(current.csrf())), now));
        assert!(sessions.authorize_at(current.token(), write(Some(current.csrf())), now));
    }

    #[test]
    fn revocation_blocks_checks_and_authorization() {
        let now = Instant::now();
        let mut sessions = PhoneSessions::default();
        let creds = issue_at(&mut sessions, now, 1);
        let write = PhoneAccess::Write {
            csrf: Some(creds.csrf()),
        };
        assert!(sessions.check_at(creds.token(), write, now));
        sessions.revoke();
        sessions.revoke();
        assert!(!sessions.check_at(creds.token(), PhoneAccess::Read, now));
        assert!(!sessions.authorize_at(creds.token(), write, now));
    }

    #[test]
    fn each_denial_leaves_the_original_idle_deadline_unchanged() {
        let issued = Instant::now();
        let near_idle = issued + Duration::from_secs(1799);
        let deadline = issued + Duration::from_secs(1800);
        let mut sessions = PhoneSessions::default();
        for denial in 0..4 {
            let creds = issue_at(&mut sessions, issued, 1);
            let denied = match denial {
                0 => sessions.authorize_at(&[0; 32], PhoneAccess::Read, near_idle),
                1 => sessions.authorize_at(
                    creds.token(),
                    PhoneAccess::Write { csrf: None },
                    near_idle,
                ),
                2 => sessions.authorize_at(
                    creds.token(),
                    PhoneAccess::Write {
                        csrf: Some(&[0; 32]),
                    },
                    near_idle,
                ),
                _ => sessions.authorize_at(&[], PhoneAccess::Read, near_idle),
            };
            assert!(!denied);
            assert!(sessions.check_at(creds.token(), PhoneAccess::Read, near_idle));
            assert!(!sessions.authorize_at(creds.token(), PhoneAccess::Read, deadline));
        }
    }

    #[test]
    fn admitted_activity_refreshes_idle_but_not_the_absolute_deadline() {
        let issued = Instant::now();
        let mut sessions = PhoneSessions::default();
        let creds = issue_at(&mut sessions, issued, 1);
        let write = PhoneAccess::Write {
            csrf: Some(creds.csrf()),
        };
        for minutes in (29..480).step_by(29) {
            let now = issued + Duration::from_secs(minutes * 60);
            assert!(sessions.authorize_at(creds.token(), write, now));
        }
        let before = issued + Duration::from_secs(28_799);
        assert!(sessions.authorize_at(creds.token(), write, before));
        let deadline = issued + Duration::from_secs(28_800);
        assert!(!sessions.authorize_at(creds.token(), write, deadline));
        assert!(!sessions.check_at(creds.token(), PhoneAccess::Read, before));
    }

    #[test]
    fn credential_issuance_does_not_restart_redeemed_policy_timers() {
        let redeemed = Instant::now();
        let mut sessions = PhoneSessions::default();
        let later = redeemed + Duration::from_secs(1799);
        let creds = sessions
            .issue_at(SessionPolicy::new(redeemed), later, |bytes| {
                bytes.fill(7);
                Some(())
            })
            .unwrap();
        let deadline = redeemed + Duration::from_secs(1800);
        assert!(!sessions.authorize_at(creds.token(), PhoneAccess::Read, deadline));
    }

    #[test]
    fn entropy_failure_leaves_no_active_credentials() {
        let now = Instant::now();
        let mut sessions = PhoneSessions::default();
        for failed_draw in [1, 2] {
            let old = issue_at(&mut sessions, now, 1);
            let mut draws = 0;
            let result = sessions.issue_at(SessionPolicy::new(now), now, |bytes| {
                draws += 1;
                bytes.fill(9);
                (draws != failed_draw).then_some(())
            });
            assert!(result.is_none());
            assert_eq!(draws, failed_draw);
            assert!(!sessions.authorize_at(old.token(), PhoneAccess::Read, now));
            assert!(!sessions.authorize_at(&[9; 32], PhoneAccess::Read, now));
        }
    }
}
