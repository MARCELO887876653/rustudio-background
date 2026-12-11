//! Candidate duration policy for integration into the existing V18 Grant.
//! Deliberately not wired to upstream MCP: the original grant implementation
//! must be recovered first. No network, token storage, or automatic grants.
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionDuration {
    OneHour,
    #[default]
    FourHours,
    EightHours,
}

impl SessionDuration {
    pub const fn duration(self) -> Duration {
        Duration::from_secs(match self {
            Self::OneHour => 3600,
            Self::FourHours => 14400,
            Self::EightHours => 28800,
        })
    }

    pub const fn from_hours(hours: u8) -> Option<Self> {
        match hours {
            1 => Some(Self::OneHour),
            4 => Some(Self::FourHours),
            8 => Some(Self::EightHours),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SessionDeadline {
    issued_at: Instant,
    duration: SessionDuration,
}

impl SessionDeadline {
    // The app must call this only from its explicit local permission UI.
    // Changing settings or receiving network traffic must not renew a grant.
    pub fn new(issued_at: Instant, duration: SessionDuration) -> Self {
        Self { issued_at, duration }
    }

    pub fn remaining(&self, now: Instant) -> Duration {
        self.duration.duration().saturating_sub(
            now.saturating_duration_since(self.issued_at)
        )
    }

    pub fn expired(&self, now: Instant) -> bool {
        self.remaining(now).is_zero()
    }

    pub fn expires_soon(&self, now: Instant) -> bool {
        let remaining = self.remaining(now);
        !remaining.is_zero() && remaining <= Duration::from_secs(300)
    }
}

// Existing V18 document/token scope, local-only restrictions, keepalive
// state, explicit revocation and lock checks remain separate mandatory gates.
// A deadline that has not expired must never grant permission by itself.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_four_hours() {
        assert_eq!(SessionDuration::default().duration().as_secs(), 14400);
    }

    #[test]
    fn only_supported_choices() {
        for hours in [0, 2, 3, 5, 24, 255] {
            assert!(SessionDuration::from_hours(hours).is_none());
        }
        for hours in [1, 4, 8] {
            assert_eq!(SessionDuration::from_hours(hours).unwrap().duration().as_secs(),
                       u64::from(hours) * 3600);
        }
    }

    #[test]
    fn no_fixed_thirty_minute_cutoff() {
        let start = Instant::now();
        let d = SessionDeadline::new(start, SessionDuration::FourHours);
        assert!(!d.expired(start + Duration::from_secs(1800)));
        assert!(!d.expired(start + Duration::from_secs(14400 - 1)));
        assert!(d.expired(start + Duration::from_secs(14400)));
    }

    #[test]
    fn warning_is_last_five_minutes_only() {
        let start = Instant::now();
        let d = SessionDeadline::new(start, SessionDuration::OneHour);
        assert!(!d.expires_soon(start + Duration::from_secs(3299)));
        assert!(d.expires_soon(start + Duration::from_secs(3300)));
        assert!(!d.expires_soon(start + Duration::from_secs(3600)));
    }

    #[test]
    fn repeated_reads_cannot_extend_session() {
        let start = Instant::now();
        let d = SessionDeadline::new(start, SessionDuration::EightHours);
        for hour in 0..8 {
            assert_eq!(d.remaining(start + Duration::from_secs(hour * 3600)).as_secs(),
                       (8-hour) * 3600);
        }
        assert!(d.expired(start + Duration::from_secs(28800)));
        assert!(d.expired(start + Duration::from_secs(28801)));
    }

    #[test]
    fn explicit_new_grant_has_its_own_deadline() {
        let start = Instant::now();
        let old = SessionDeadline::new(start, SessionDuration::OneHour);
        let now = start + Duration::from_secs(3601);
        let new = SessionDeadline::new(now, SessionDuration::FourHours);
        assert!(old.expired(now));
        assert_eq!(new.remaining(now).as_secs(), 14400);
    }
}
