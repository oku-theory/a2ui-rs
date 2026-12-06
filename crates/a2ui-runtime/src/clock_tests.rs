use rstest::rstest;
use speculoos::prelude::*;

use super::*;

#[rstest]
#[case::epoch(0, "1970-01-01T00:00:00.000Z")]
#[case::millis(1, "1970-01-01T00:00:00.001Z")]
#[case::leap_day(951_782_400_000, "2000-02-29T00:00:00.000Z")]
#[case::end_of_year(1_798_761_599_999, "2026-12-31T23:59:59.999Z")]
#[case::this_day(1_796_464_800_000, "2026-12-05T10:00:00.000Z")]
fn fixed_clock_iso8601_spells_the_time_it_shows(#[case] ms: u64, #[case] iso: &str) {
    let clock = FixedClock::new(ms);

    assert_that!(clock.now_iso8601()).is_equal_to(iso.to_owned());
    assert_that!(clock.now_ms()).is_equal_to(ms);
}

#[test]
fn fixed_clock_advance_moves_both_readings() {
    let clock = FixedClock::new(1000);

    clock.advance(1500);

    assert_that!(clock.now_ms()).is_equal_to(2500);
    assert_that!(clock.now_iso8601()).is_equal_to("1970-01-01T00:00:02.500Z".to_owned());
}

#[test]
fn fixed_clock_advance_saturates() {
    let clock = FixedClock::new(u64::MAX - 1);

    clock.advance(10);

    assert_that!(clock.now_ms()).is_equal_to(u64::MAX);
}

#[test]
fn fixed_clock_default_shows_the_epoch() {
    assert_that!(FixedClock::default().now_ms()).is_equal_to(0);
}
