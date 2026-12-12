use speculoos::prelude::*;

use super::*;

#[test]
fn delay_no_deadline_is_none() {
    assert_that!(delay_ms(5_000, None, None)).is_none();
}

#[test]
fn delay_future_deadline_waits_until_it() {
    assert_that!(delay_ms(5_000, Some(5_250), None)).is_equal_to(Some(250));
}

#[test]
fn delay_past_deadline_with_no_earlier_pass_fires_at_once() {
    assert_that!(delay_ms(5_000, Some(4_000), None)).is_equal_to(Some(0));
}

#[test]
fn delay_past_deadline_after_a_pass_waits_out_the_interval() {
    assert_that!(delay_ms(5_000, Some(4_000), Some(4_600))).is_equal_to(Some(600));
}

#[test]
fn delay_deadline_inside_the_interval_waits_for_the_interval() {
    assert_that!(delay_ms(5_000, Some(5_100), Some(5_000)))
        .is_equal_to(Some(MIN_EXPIRE_INTERVAL_MS as u32));
}

#[test]
fn delay_deadline_after_the_interval_waits_for_the_deadline() {
    assert_that!(delay_ms(5_000, Some(9_000), Some(5_000))).is_equal_to(Some(4_000));
}

#[test]
fn delay_beyond_the_timer_range_is_clamped() {
    assert_that!(delay_ms(0, Some(u64::MAX), None)).is_equal_to(Some(MAX_DELAY_MS));
    assert_that!(delay_ms(0, Some(u64::from(MAX_DELAY_MS) + 1), None))
        .is_equal_to(Some(MAX_DELAY_MS));
}

#[test]
fn delay_largest_pass_time_saturates() {
    assert_that!(delay_ms(0, Some(0), Some(u64::MAX))).is_equal_to(Some(MAX_DELAY_MS));
}

#[test]
fn may_expire_first_pass_is_allowed() {
    assert_that!(may_expire(0, None)).is_true();
}

#[test]
fn may_expire_inside_the_interval_is_refused() {
    assert_that!(may_expire(5_999, Some(5_000))).is_false();
}

#[test]
fn may_expire_at_the_interval_is_allowed() {
    assert_that!(may_expire(6_000, Some(5_000))).is_true();
}

#[test]
fn may_expire_clock_behind_the_last_pass_is_refused() {
    assert_that!(may_expire(4_000, Some(5_000))).is_false();
}

#[test]
fn past_deadline_fixed_clock_does_not_loop() {
    // A deadline that stays in the past, as a re-asked call with no timeout leaves it: each
    // pass the timer runs is the interval after the previous one, never at once.
    let now = 10_000;
    let mut last = None;
    let mut passes = 0;
    let mut elapsed = 0_u64;
    while elapsed < 10_000 {
        let delay = u64::from(delay_ms(now + elapsed, Some(now), last).unwrap_or(0));
        elapsed += delay;
        if may_expire(now + elapsed, last) {
            last = Some(now + elapsed);
            passes += 1;
        }
        assert_that!(passes).is_less_than_or_equal_to(11);
        // A zero delay after the first pass would be a hot loop.
        assert_that!(delay == 0 && passes > 1).is_false();
    }
    assert_that!(passes).is_equal_to(11);
}
