use speculoos::prelude::*;

use super::*;
use crate::limits::MAX_QUOTED_CHARS;

#[test]
fn call_failure_reads_back_code_and_message() {
    let failure = CallFailure::new("NOT_FOUND", "no such record");

    assert_that!(failure.code()).is_equal_to("NOT_FOUND");
    assert_that!(failure.message()).is_equal_to("no such record");
}

#[test]
fn call_failure_message_with_control_characters_is_escaped() {
    let failure = CallFailure::new("E", "a\u{1b}[2J\nb");

    assert_that!(failure.message()).is_equal_to("a\\u{1b}[2J\\nb");
}

#[test]
fn call_failure_message_past_the_quote_cap_is_elided() {
    let failure = CallFailure::new("E", &"x".repeat(MAX_QUOTED_CHARS + 500));

    assert_that!(failure.message()).contains("characters elided");
    assert_that!(failure.message().chars().count() < MAX_QUOTED_CHARS + 100).is_true();
}

#[test]
fn call_failure_rpc_codes_are_the_protocol_spellings() {
    assert_that!(CallFailure::TIMEOUT).is_equal_to("TIMEOUT");
    assert_that!(CallFailure::CANCELLED).is_equal_to("CANCELLED");
    assert_that!(CallFailure::DISPOSED).is_equal_to("DISPOSED");
    assert_that!(CallFailure::DUPLICATE).is_equal_to("DUPLICATE");
    assert_that!(CallFailure::NO_LISTENER).is_equal_to("NO_LISTENER");
}

#[test]
fn call_failure_as_error_is_an_expression_error_with_its_message() {
    let error = CallFailure::new("NOT_FOUND", "no such record").error();

    assert_that!(error.code()).is_equal_to(crate::ErrorCode::ExpressionError);
    assert_that!(error.to_string())
        .is_equal_to("Call to the agent failed (NOT_FOUND): no such record".to_owned());
}
