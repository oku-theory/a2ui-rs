//! The time a processor reads: a host trait, and a settable clock for tests.

use std::fmt::Debug;
use std::sync::{Mutex, PoisonError};

/// Where a processor reads the time from.
///
/// The runtime never reads a system clock itself. The bounds let a processor cross threads.
pub trait Clock: Debug + Send + Sync {
    /// The current time as an ISO 8601 UTC timestamp, such as `2026-12-05T10:00:00.000Z`.
    fn now_iso8601(&self) -> String;

    /// The current time in milliseconds since the Unix epoch.
    fn now_ms(&self) -> u64;
}

/// A clock that stands still until told to move; every crate's tests share it.
#[derive(Debug, Default)]
pub struct FixedClock {
    ms: Mutex<u64>,
}

impl FixedClock {
    /// A clock showing `ms` milliseconds since the Unix epoch.
    pub fn new(ms: u64) -> Self {
        Self { ms: Mutex::new(ms) }
    }

    /// Moves this clock `ms` milliseconds forward, saturating at the largest time it holds.
    pub fn advance(&self, ms: u64) {
        let mut now = self.ms.lock().unwrap_or_else(PoisonError::into_inner);
        *now = now.saturating_add(ms);
    }
}

impl Clock for FixedClock {
    fn now_iso8601(&self) -> String {
        iso8601(self.now_ms())
    }

    fn now_ms(&self) -> u64 {
        *self.ms.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `ms` since the epoch as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
fn iso8601(ms: u64) -> String {
    let days = ms / 86_400_000;
    let of_day = ms % 86_400_000;
    let (year, month, day) = civil(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        of_day / 3_600_000,
        of_day / 60_000 % 60,
        of_day / 1000 % 60,
        of_day % 1000,
    )
}

/// The proleptic Gregorian `(year, month, day)` of `days` since 1970-01-01.
fn civil(days: u64) -> (u64, u64, u64) {
    // Howard Hinnant's `civil_from_days`, shifted to start the year on 1 March.
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
#[path = "clock_tests.rs"]
mod tests;
