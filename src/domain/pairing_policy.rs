//! In-memory lifecycle policy for phone pairing. These states hold no credentials
//! and do not authenticate requests on their own. Callers own credential verification,
//! rate limits and authorization, and must serialize transitions on each live state.
//! Supply fresh timestamps from the same monotonic clock inside that serialization
//! boundary, not request-supplied or queued timestamps. Discard states on restart.

use std::time::{Duration, Instant};

const PIN_LIFETIME: Duration = Duration::from_secs(5 * 60);
const MAX_PIN_FAILURES: u8 = 5;
const SESSION_IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);
const SESSION_ABSOLUTE_LIMIT: Duration = Duration::from_secs(8 * 60 * 60);

/// A single PIN challenge from issuance through a terminal state.
pub struct PinChallenge {
    issued_at: Instant,
    state: ChallengeState,
}

enum ChallengeState {
    Pending { failures: u8 },
    Consumed,
    Locked,
    Expired,
}

/// Internal reasons a challenge did not redeem, not wire responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinRejection {
    /// A live challenge received a mismatch and still accepts attempts.
    Mismatch,
    /// The fifth mismatch locked the challenge permanently.
    Locked,
    /// A previous attempt redeemed the challenge.
    Consumed,
    /// The challenge reached its five-minute deadline before redemption.
    Expired,
    /// The supplied time precedes issuance.
    ClockRegression,
}

impl PinChallenge {
    /// Start a fresh challenge at issuance, with no failed attempts.
    pub fn new(issued_at: Instant) -> Self {
        Self {
            issued_at,
            state: ChallengeState::Pending { failures: 0 },
        }
    }

    /// Apply one admitted attempt. `pin_matches` must come from the caller's
    /// constant-time verification against this exact challenge, not the client.
    /// `Ok(())` consumes the challenge; issue at most one session from it.
    /// A terminal challenge never changes state, regardless of the match result.
    pub fn redeem(&mut self, now: Instant, pin_matches: bool) -> Result<(), PinRejection> {
        let failures = match self.state {
            ChallengeState::Pending { failures } => failures,
            ChallengeState::Consumed => return Err(PinRejection::Consumed),
            ChallengeState::Locked => return Err(PinRejection::Locked),
            ChallengeState::Expired => return Err(PinRejection::Expired),
        };
        let age = now
            .checked_duration_since(self.issued_at)
            .ok_or(PinRejection::ClockRegression)?;
        if age >= PIN_LIFETIME {
            self.state = ChallengeState::Expired;
            return Err(PinRejection::Expired);
        }
        if pin_matches {
            self.state = ChallengeState::Consumed;
            return Ok(());
        }
        let failures = failures + 1;
        if failures == MAX_PIN_FAILURES {
            self.state = ChallengeState::Locked;
            Err(PinRejection::Locked)
        } else {
            self.state = ChallengeState::Pending { failures };
            Err(PinRejection::Mismatch)
        }
    }
}

/// Expiry and revocation state for one issued phone session, independent of its token.
pub struct SessionPolicy {
    issued_at: Instant,
    last_activity: Instant,
    terminal: Option<SessionRejection>,
}

/// Internal reasons a session cannot be used, not wire responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionRejection {
    /// At least 30 minutes have elapsed since issuance or last accepted activity.
    IdleExpired,
    /// At least eight hours have elapsed since issuance.
    AbsoluteExpired,
    /// The session was explicitly revoked.
    Revoked,
    /// The supplied time precedes issuance or last accepted activity.
    ClockRegression,
}

impl SessionPolicy {
    /// Start the idle and absolute timers at session issuance.
    pub(crate) fn new(issued_at: Instant) -> Self {
        Self {
            issued_at,
            last_activity: issued_at,
            terminal: None,
        }
    }

    /// Check liveness without refreshing idle time. Observed expiry is permanent.
    /// Both deadlines are exclusive; if both have passed when first observed,
    /// report absolute expiry.
    pub fn check(&mut self, now: Instant) -> Result<(), SessionRejection> {
        if let Some(reason) = self.terminal {
            return Err(reason);
        }
        let idle = now
            .checked_duration_since(self.last_activity)
            .ok_or(SessionRejection::ClockRegression)?;
        // Last activity cannot precede issuance.
        let reason = if now.duration_since(self.issued_at) >= SESSION_ABSOLUTE_LIMIT {
            SessionRejection::AbsoluteExpired
        } else if idle >= SESSION_IDLE_LIMIT {
            SessionRejection::IdleExpired
        } else {
            return Ok(());
        };
        self.terminal = Some(reason);
        Err(reason)
    }

    /// Check liveness and refresh idle time only on success. Call only for
    /// authenticated, authorized activity, never for rejected requests.
    pub fn record_activity(&mut self, now: Instant) -> Result<(), SessionRejection> {
        self.check(now)?;
        self.last_activity = now;
        Ok(())
    }

    /// Irreversibly deny future use. Repeated revocation has the same effect.
    pub fn revoke(&mut self) {
        self.terminal = Some(SessionRejection::Revoked);
    }
}

#[cfg(test)]
mod tests {
    use super::{PinChallenge, PinRejection, SessionPolicy, SessionRejection};
    use std::time::{Duration, Instant};

    #[test]
    fn pin_is_valid_before_but_not_at_five_minutes() {
        let issued = Instant::now();
        let before = issued + Duration::from_millis(299_999);
        let deadline = issued + Duration::from_secs(300);
        assert_eq!(PinChallenge::new(issued).redeem(before, true), Ok(()));

        let mut challenge = PinChallenge::new(issued);
        assert_eq!(challenge.redeem(deadline, true), Err(PinRejection::Expired));
        // Once observed expired, even a stale timestamp cannot reopen it.
        assert_eq!(challenge.redeem(before, true), Err(PinRejection::Expired));
    }

    #[test]
    fn pin_is_consumed_by_the_first_match() {
        let issued = Instant::now();
        let mut challenge = PinChallenge::new(issued);
        for _ in 0..4 {
            assert_eq!(challenge.redeem(issued, false), Err(PinRejection::Mismatch));
        }
        assert_eq!(challenge.redeem(issued, true), Ok(()));
        assert_eq!(challenge.redeem(issued, true), Err(PinRejection::Consumed));
        assert_eq!(challenge.redeem(issued, false), Err(PinRejection::Consumed));
    }

    #[test]
    fn fifth_mismatch_locks_only_that_challenge() {
        let issued = Instant::now();
        let mut challenge = PinChallenge::new(issued);
        for _ in 0..4 {
            assert_eq!(challenge.redeem(issued, false), Err(PinRejection::Mismatch));
        }
        assert_eq!(challenge.redeem(issued, false), Err(PinRejection::Locked));
        assert_eq!(challenge.redeem(issued, true), Err(PinRejection::Locked));
        assert_eq!(challenge.redeem(issued, false), Err(PinRejection::Locked));
        assert_eq!(PinChallenge::new(issued).redeem(issued, true), Ok(()));
    }

    #[test]
    fn session_check_does_not_extend_the_thirty_minute_idle_deadline() {
        let issued = Instant::now();
        let before = issued + Duration::from_millis(1_799_999);
        let deadline = issued + Duration::from_secs(1_800);
        let mut session = SessionPolicy::new(issued);
        assert_eq!(session.check(before), Ok(()));
        assert_eq!(
            session.record_activity(deadline),
            Err(SessionRejection::IdleExpired)
        );
        assert_eq!(session.check(before), Err(SessionRejection::IdleExpired));
    }

    #[test]
    fn accepted_activity_restarts_idle_from_the_time_of_activity() {
        let issued = Instant::now();
        let mut session = SessionPolicy::new(issued);
        let activity = issued + Duration::from_secs(1_790);
        assert_eq!(session.record_activity(activity), Ok(()));
        assert_eq!(session.check(issued + Duration::from_secs(1_800)), Ok(()));
        assert_eq!(
            session.check(activity + Duration::from_millis(1_799_999)),
            Ok(())
        );
        assert_eq!(
            session.check(activity + Duration::from_secs(1_800)),
            Err(SessionRejection::IdleExpired)
        );
    }

    #[test]
    fn frequent_activity_cannot_extend_the_eight_hour_deadline() {
        let issued = Instant::now();
        let mut session = SessionPolicy::new(issued);
        for minutes in (20..480).step_by(20) {
            assert_eq!(
                session.record_activity(issued + Duration::from_secs(minutes * 60)),
                Ok(())
            );
        }
        assert_eq!(
            session.record_activity(issued + Duration::from_millis(28_799_999)),
            Ok(())
        );
        assert_eq!(
            session.record_activity(issued + Duration::from_secs(28_800)),
            Err(SessionRejection::AbsoluteExpired)
        );
        assert_eq!(
            session.check(issued + Duration::from_secs(28_801)),
            Err(SessionRejection::AbsoluteExpired)
        );
    }

    #[test]
    fn revoked_session_cannot_be_checked_or_refreshed_successfully() {
        let issued = Instant::now();
        let mut session = SessionPolicy::new(issued);
        assert_eq!(session.record_activity(issued), Ok(()));
        session.revoke();
        assert_eq!(session.check(issued), Err(SessionRejection::Revoked));
        assert_eq!(
            session.record_activity(issued + Duration::from_secs(1)),
            Err(SessionRejection::Revoked)
        );
        session.revoke();
        assert_eq!(
            session.check(issued + Duration::from_secs(28_800)),
            Err(SessionRejection::Revoked)
        );
    }

    #[test]
    fn timestamps_before_issuance_or_last_activity_are_rejected() {
        let early = Instant::now();
        let issued = early + Duration::from_secs(10);
        let mut challenge = PinChallenge::new(issued);
        assert_eq!(
            challenge.redeem(early, true),
            Err(PinRejection::ClockRegression)
        );
        assert_eq!(challenge.redeem(issued, true), Ok(()));

        let mut session = SessionPolicy::new(issued);
        assert_eq!(session.check(early), Err(SessionRejection::ClockRegression));
        let activity = issued + Duration::from_secs(20);
        assert_eq!(session.record_activity(activity), Ok(()));
        assert_eq!(
            session.record_activity(issued),
            Err(SessionRejection::ClockRegression)
        );
        assert_eq!(session.check(issued + Duration::from_secs(1_800)), Ok(()));
    }
}
