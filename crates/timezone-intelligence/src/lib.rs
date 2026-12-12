//! Shared, deterministic timezone resolution for broker/server timestamps.
//!
//! Source timestamps from broker reports are often naive local datetimes. This
//! crate converts them only when a verified offset schedule is available.
//! It deliberately rejects repeated and skipped wall-clock intervals.

use chrono::{DateTime, Duration, FixedOffset, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffsetTransition {
    /// Effective broker-server local wall-clock time, inclusive.
    pub effective_at: String,
    /// UTC offset in minutes from this transition onward.
    pub offset_minutes: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffsetSchedule {
    pub base_utc_offset_minutes: i32,
    #[serde(default)]
    pub transitions: Vec<OffsetTransition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTimestamp {
    pub utc: DateTime<Utc>,
    pub applied_offset_minutes: i32,
    pub source_local: NaiveDateTime,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TimezoneError {
    #[error("base UTC offset must be between -720 and +840 minutes")]
    InvalidBaseOffset,
    #[error("transition UTC offset must be between -720 and +840 minutes")]
    InvalidTransitionOffset,
    #[error("at most 64 historical timezone transitions are supported")]
    TooManyTransitions,
    #[error("transition timestamp must use YYYY-MM-DD HH:mm:ss")]
    InvalidTransitionTimestamp,
    #[error("timezone transitions must be strictly increasing")]
    TransitionsNotOrdered,
    #[error("source timestamp is not a supported local datetime")]
    InvalidSourceTimestamp,
    #[error("source timestamp falls in a repeated server-clock interval")]
    AmbiguousLocalTime,
    #[error("source timestamp falls in a skipped server-clock interval")]
    NonexistentLocalTime,
    #[error("resolved timestamp is outside the supported datetime range")]
    OutOfRange,
}

impl OffsetSchedule {
    pub fn validate(&self) -> Result<(), TimezoneError> {
        if !(-720..=840).contains(&self.base_utc_offset_minutes) {
            return Err(TimezoneError::InvalidBaseOffset);
        }
        if self.transitions.len() > 64 {
            return Err(TimezoneError::TooManyTransitions);
        }
        let mut previous: Option<NaiveDateTime> = None;
        for transition in &self.transitions {
            if !(-720..=840).contains(&transition.offset_minutes) {
                return Err(TimezoneError::InvalidTransitionOffset);
            }
            let at = parse_local(&transition.effective_at)
                .ok_or(TimezoneError::InvalidTransitionTimestamp)?;
            if previous.is_some_and(|value| at <= value) {
                return Err(TimezoneError::TransitionsNotOrdered);
            }
            previous = Some(at);
        }
        Ok(())
    }

    pub fn resolve(&self, raw: &str) -> Result<ResolvedTimestamp, TimezoneError> {
        self.validate()?;
        let local = parse_local(raw).ok_or(TimezoneError::InvalidSourceTimestamp)?;
        let mut current = self.base_utc_offset_minutes;
        for transition in &self.transitions {
            let at = parse_local(&transition.effective_at)
                .ok_or(TimezoneError::InvalidTransitionTimestamp)?;
            let next = transition.offset_minutes;
            if next < current {
                let repeated_start = at.checked_sub_signed(Duration::minutes((current - next) as i64)).ok_or(TimezoneError::OutOfRange)?;
                if local >= repeated_start && local < at {
                    return Err(TimezoneError::AmbiguousLocalTime);
                }
            } else if next > current {
                let missing_end = at.checked_add_signed(Duration::minutes((next - current) as i64)).ok_or(TimezoneError::OutOfRange)?;
                if local >= at && local < missing_end {
                    return Err(TimezoneError::NonexistentLocalTime);
                }
            }
            if local >= at {
                current = next;
            } else {
                break;
            }
        }
        let offset = FixedOffset::east_opt(current * 60).ok_or(TimezoneError::OutOfRange)?;
        let aware = offset.from_local_datetime(&local).single().ok_or(TimezoneError::OutOfRange)?;
        Ok(ResolvedTimestamp {
            utc: aware.with_timezone(&Utc),
            applied_offset_minutes: current,
            source_local: local,
        })
    }
}

pub fn parse_local(raw: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(raw, "%Y.%m.%d %H:%M:%S"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule() -> OffsetSchedule {
        OffsetSchedule {
            base_utc_offset_minutes: 180,
            transitions: vec![OffsetTransition {
                effective_at: "2026-10-25 03:00:00".into(),
                offset_minutes: 120,
            }],
        }
    }

    #[test]
    fn resolves_using_historical_offset() {
        let schedule = schedule();
        let before = schedule.resolve("2026.10.24 12:00:00").unwrap();
        let after = schedule.resolve("2026.11.04 12:00:00").unwrap();
        assert_eq!(before.utc.to_rfc3339(), "2026-10-24T09:00:00+00:00");
        assert_eq!(after.utc.to_rfc3339(), "2026-11-04T10:00:00+00:00");
        assert_eq!(before.applied_offset_minutes, 180);
        assert_eq!(after.applied_offset_minutes, 120);
    }

    #[test]
    fn rejects_repeated_dst_hour() {
        assert_eq!(schedule().resolve("2026-10-25 02:30:00"), Err(TimezoneError::AmbiguousLocalTime));
    }

    #[test]
    fn rejects_skipped_dst_hour() {
        let schedule = OffsetSchedule {
            base_utc_offset_minutes: 120,
            transitions: vec![OffsetTransition {
                effective_at: "2026-03-29 02:00:00".into(),
                offset_minutes: 180,
            }],
        };
        assert_eq!(schedule.resolve("2026-03-29 02:30:00"), Err(TimezoneError::NonexistentLocalTime));
    }

    #[test]
    fn rejects_unordered_transitions() {
        let schedule = OffsetSchedule {
            base_utc_offset_minutes: 180,
            transitions: vec![
                OffsetTransition { effective_at: "2026-10-25 03:00:00".into(), offset_minutes: 120 },
                OffsetTransition { effective_at: "2026-03-29 02:00:00".into(), offset_minutes: 180 },
            ],
        };
        assert_eq!(schedule.validate(), Err(TimezoneError::TransitionsNotOrdered));
    }

    #[test]
    fn supports_no_dst_fixed_offset_profile() {
        let schedule = OffsetSchedule { base_utc_offset_minutes: 60, transitions: vec![] };
        assert_eq!(schedule.resolve("2026-01-01 12:00:00").unwrap().utc.to_rfc3339(), "2026-01-01T11:00:00+00:00");
    }
}
