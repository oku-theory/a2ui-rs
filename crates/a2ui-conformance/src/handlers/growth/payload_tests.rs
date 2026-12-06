use rstest::rstest;
use serde_json::json;
use speculoos::prelude::*;

use super::*;

#[rstest]
#[case::literal_only(json!(["[]"]), 3, "[]")]
#[case::repeat_numbers_from_zero(json!([{"repeat": "x{i}"}]), 3, "x0x1x2")]
#[case::separator_between_copies(json!(["[", {"repeat": "{i}", "separator": ", "}, "]"]), 3, "[0, 1, 2]")]
#[case::separator_not_after_one_copy(json!([{"repeat": "{i}", "separator": ","}]), 1, "0")]
#[case::every_i_replaced(json!([{"repeat": "{i}-{i}", "separator": " "}]), 2, "0-0 1-1")]
#[case::no_copy_at_size_zero(json!(["<", {"repeat": "a"}, ">"]), 0, "<>")]
fn expand_writes_the_template_at_size_n(
    #[case] template: Value,
    #[case] n: u64,
    #[case] expected: &str,
) {
    assert_that!(expand(&template, n, "t")).is_equal_to(Ok(expected.to_owned()));
}

#[rstest]
#[case::not_a_list(json!("x"))]
#[case::empty_list(json!([]))]
#[case::number_segment(json!([1]))]
#[case::repeat_missing(json!([{"separator": ","}]))]
#[case::repeat_not_a_string(json!([{"repeat": 1}]))]
#[case::unknown_key(json!([{"repeat": "a", "times": 2}]))]
fn expand_refuses_a_malformed_template(#[case] template: Value) {
    assert_that!(expand(&template, 2, "t")).is_err();
}
