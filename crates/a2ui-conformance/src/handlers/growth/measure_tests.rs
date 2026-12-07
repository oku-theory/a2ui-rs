use std::time::Duration;

use speculoos::prelude::*;

use super::*;

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

#[test]
fn medians_discard_a_warmup_and_alternate_the_sizes() {
    let mut calls = Vec::new();
    let result = medians(|large| {
        calls.push(large);
        Ok(ms(1))
    });
    assert_that!(result).is_ok();
    let expected: Vec<bool> = [false, true]
        .into_iter()
        .chain([false, true].repeat(RUNS))
        .collect();
    assert_that!(calls).is_equal_to(expected);
}

#[test]
fn medians_ignore_an_outlier_of_each_size() {
    // Warmup 100/100, then small 1, 9, 2, 3, 4 and large 10, 90, 20, 30, 40 (milliseconds).
    let mut small = vec![100, 1, 9, 2, 3, 4].into_iter();
    let mut large = vec![100, 10, 90, 20, 30, 40].into_iter();
    let result = medians(|is_large| {
        let next = if is_large { large.next() } else { small.next() };
        Ok(ms(next.expect("a run left")))
    });
    assert_that!(result).is_equal_to(Ok(Medians {
        small: ms(3),
        large: ms(30),
    }));
}

#[test]
fn medians_end_at_the_first_failed_run() {
    let mut runs = 0;
    let result = medians(|_| {
        runs += 1;
        Err("boom".to_owned())
    });
    assert_that!(result).is_equal_to(Err("boom".to_owned()));
    assert_that!(runs).is_equal_to(1);
}

#[test]
fn within_accepts_a_ratio_at_the_limit() {
    let medians = Medians {
        small: ms(10),
        large: ms(80),
    };
    assert_that!(within(&medians, 8.0, "t")).is_ok();
}

#[test]
fn within_refuses_a_ratio_above_the_limit() {
    let medians = Medians {
        small: ms(10),
        large: ms(81),
    };
    let message = within(&medians, 8.0, "t").unwrap_err();
    assert_that!(message.contains("8.10 times as long")).is_true();
}

#[test]
fn within_refuses_a_smaller_size_that_ran_in_no_time() {
    let medians = Medians {
        small: Duration::ZERO,
        large: ms(1),
    };
    assert_that!(within(&medians, 8.0, "t")).is_err();
}
