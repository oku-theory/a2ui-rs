use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::{Edge, local, number, step, zoned};

#[rstest]
#[case::whole("42", json!(42))]
#[case::negative_zero("-0", json!(0))]
#[case::fraction("0.5", json!(0.5))]
#[case::at_two_pow_53("9007199254740992", json!(9_007_199_254_740_992_i64))]
#[case::past_two_pow_53("18014398509481984", json!(18_014_398_509_481_984.0))]
#[case::unparsed("", Value::Null)]
#[case::text("abc", Value::Null)]
fn number_parses_a_range_value_to_its_json_form(#[case] text: &str, #[case] expected: Value) {
    let parsed = number(text.to_owned());
    assert_that!(parsed).is_equal_to(&expected);
    assert_that!(parsed.is_i64()).is_equal_to(expected.is_i64());
}

#[rstest]
#[case::steps_split_the_range(Some(0.0), Some(10.0), Some(4.0), "2.5")]
#[case::min_defaults_to_zero(None, Some(10.0), Some(5.0), "2")]
#[case::offset_range(Some(10.0), Some(20.0), Some(2.0), "5")]
#[case::no_steps(Some(0.0), Some(10.0), None, "any")]
#[case::zero_steps(Some(0.0), Some(10.0), Some(0.0), "any")]
#[case::no_max(Some(0.0), None, Some(4.0), "any")]
#[case::empty_range(Some(5.0), Some(5.0), Some(4.0), "any")]
fn step_divides_the_range_by_its_steps_or_is_any(
    #[case] min: Option<f64>,
    #[case] max: Option<f64>,
    #[case] steps: Option<f64>,
    #[case] expected: &str,
) {
    assert_that!(step(min, max, steps)).is_equal_to(expected.to_owned());
}

#[rstest]
#[case::date_of_a_date("date", "2025-06-15", "2025-06-15")]
#[case::date_of_a_date_time("date", "2025-06-15T09:30:00Z", "2025-06-15")]
#[case::time_drops_z_and_zero_seconds("time", "09:30:00Z", "09:30")]
#[case::time_drops_an_offset("time", "09:30:15+02:00", "09:30:15")]
#[case::time_drops_a_negative_offset("time", "09:30:00.5-05:00", "09:30:00.5")]
#[case::time_without_offset("time", "09:30", "09:30")]
#[case::time_of_a_date_time("time", "2025-06-15T09:30:00Z", "09:30")]
#[case::date_time_drops_its_offset(
    "datetime-local",
    "2025-06-15T09:30:15+02:00",
    "2025-06-15T09:30:15"
)]
#[case::date_time_drops_zero_seconds("datetime-local", "2025-06-15T09:30:00Z", "2025-06-15T09:30")]
#[case::date_time_keeps_a_whole_hour("datetime-local", "2025-06-15T09:00", "2025-06-15T09:00")]
#[case::date_time_of_a_whole_hour_drops_zero_seconds(
    "datetime-local",
    "2025-06-15T09:00:00Z",
    "2025-06-15T09:00"
)]
#[case::date_time_keeps_a_fraction(
    "datetime-local",
    "2025-06-15T09:30:00.5Z",
    "2025-06-15T09:30:00.5"
)]
#[case::date_time_of_a_date("datetime-local", "2025-06-15", "")]
#[case::date_time_of_a_time("datetime-local", "09:30:00Z", "")]
#[case::empty("time", "", "")]
fn local_value_keeps_the_part_an_input_holds_without_its_offset(
    #[case] kind: &str,
    #[case] text: &str,
    #[case] expected: &str,
) {
    assert_that!(local(kind, text, Edge::Value)).is_equal_to(expected.to_owned());
}

#[rstest]
#[case::min_of_a_date(Edge::Min, "2025-01-01", "2025-01-01T00:00")]
#[case::max_of_a_date(Edge::Max, "2025-12-31", "2025-12-31T23:59:59.999")]
#[case::min_of_a_date_time(Edge::Min, "2025-01-01T08:00:00Z", "2025-01-01T08:00:00")]
#[case::max_of_a_time(Edge::Max, "18:00:00Z", "")]
#[case::empty(Edge::Min, "", "")]
fn local_date_time_bound_of_a_date_covers_that_whole_day(
    #[case] edge: Edge,
    #[case] text: &str,
    #[case] expected: &str,
) {
    assert_that!(local("datetime-local", text, edge)).is_equal_to(expected.to_owned());
}

#[rstest]
#[case::keeps_z("11:00", "09:30:00Z", "11:00:00Z")]
#[case::keeps_an_offset("11:00:15", "09:30:00+05:00", "11:00:15+05:00")]
#[case::date_time(
    "2025-06-16T11:00",
    "2025-06-15T09:30:00-04:00",
    "2025-06-16T11:00:00-04:00"
)]
#[case::model_without_offset("11:00", "09:30", "11:00:00")]
#[case::date_time_without_offset("2025-01-31T09:30", "2025-01-01T08:00:00", "2025-01-31T09:30:00")]
#[case::seconds_kept("11:00:15", "09:30", "11:00:15")]
#[case::model_unset("11:00", "", "11:00:00")]
#[case::date_only_text("2025-06-16", "2025-06-15T09:30:00Z", "2025-06-16")]
#[case::date_only_model("2025-06-16", "2025-06-15", "2025-06-16")]
#[case::cleared("", "09:30:00Z", "")]
fn zoned_writes_the_local_text_in_the_model_s_offset(
    #[case] text: &str,
    #[case] model: &str,
    #[case] expected: &str,
) {
    assert_that!(zoned(text, model)).is_equal_to(expected.to_owned());
}

#[rstest]
#[case::whole(2.0, "2")]
#[case::fraction(2.5, "2.5")]
#[case::infinite(f64::INFINITY, "")]
fn shown_number_writes_a_whole_number_without_a_fraction(
    #[case] number: f64,
    #[case] expected: &str,
) {
    assert_that!(super::shown_number(number)).is_equal_to(expected.to_owned());
}
