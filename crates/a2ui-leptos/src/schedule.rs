//! When the host's one timer fires: the pure arithmetic behind it.
//!
//! The host expires calls on a timer set for the next deadline, but never twice within
//! [`MIN_EXPIRE_INTERVAL_MS`]: a timed-out binding call is not cached by the runtime, so an
//! immediate re-evaluation would ask the agent again in a hot loop.

/// The shortest time between two expire passes, in milliseconds.
pub const MIN_EXPIRE_INTERVAL_MS: u64 = 1000;

/// The longest delay a browser timer holds, in milliseconds: `2^31 - 1`.
pub(crate) const MAX_DELAY_MS: u32 = 2_147_483_647;

/// The delay before the next expire pass, or `None` when no call has a deadline.
///
/// `now` is the time, `deadline` the earliest deadline of a call in flight and `last` the time
/// of the last pass. The pass comes at the deadline, but not before the interval after `last`;
/// a past time fires at once, and a later one beyond the timer's range is clamped to it.
pub(crate) fn delay_ms(now: u64, deadline: Option<u64>, last: Option<u64>) -> Option<u32> {
    let deadline = deadline?;
    let earliest = last.map_or(deadline, |last| {
        deadline.max(last.saturating_add(MIN_EXPIRE_INTERVAL_MS))
    });
    let delay = earliest.saturating_sub(now);
    Some(u32::try_from(delay).map_or(MAX_DELAY_MS, |delay| delay.min(MAX_DELAY_MS)))
}

/// Whether an expire pass may run at `now`, given the time of the last one.
pub(crate) fn may_expire(now: u64, last: Option<u64>) -> bool {
    last.is_none_or(|last| now >= last.saturating_add(MIN_EXPIRE_INTERVAL_MS))
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;
