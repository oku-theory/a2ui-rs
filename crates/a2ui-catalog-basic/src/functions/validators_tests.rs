use a2ui_runtime::{
    AgentMessage, CatalogSet, Category, ErrorCode, FixedClock, FunctionRegistry, MessageLimits,
    MessageProcessor, Severity,
};
use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::super::test_support::call;
use crate::{BasicOptions, CATALOG_ID, functions};

/// `{"valid": valid}`, the result every validator returns.
fn valid(valid: bool) -> Value {
    json!({ "valid": valid })
}

#[rstest]
#[case::string(json!("hello"), true)]
#[case::empty_string(json!(""), false)]
#[case::null(json!(null), false)]
#[case::array(json!([1, 2]), true)]
#[case::empty_array(json!([]), false)]
#[case::empty_object(json!({}), true)]
#[case::zero(json!(0), true)]
#[case::false_(json!(false), true)]
fn required_rows_give_validity(#[case] value: Value, #[case] expected: bool) {
    let result = call("required", json!({ "value": value }));
    assert_that!(result.unwrap()).is_equal_to(valid(expected));
}

#[rstest]
#[case::within(json!({"value": "hello", "min": 3, "max": 10}), true)]
#[case::too_short(json!({"value": "hi", "min": 3}), false)]
#[case::too_long(json!({"value": "hello world", "max": 5}), false)]
#[case::at_both_bounds(json!({"value": "abc", "min": 3, "max": 3}), true)]
#[case::array_items(json!({"value": ["a", "b", "c"], "min": 2, "max": 4}), true)]
#[case::array_too_short(json!({"value": ["a"], "min": 2}), false)]
#[case::null_is_zero(json!({"value": null, "max": 10}), true)]
#[case::null_below_min(json!({"value": null, "min": 1}), false)]
#[case::astral_by_code_points(json!({"value": "😀😀", "max": 2}), true)]
#[case::number_as_text(json!({"value": 12345, "max": 4}), false)]
fn length_rows_give_validity(#[case] args: Value, #[case] expected: bool) {
    assert_that!(call("length", args).unwrap()).is_equal_to(valid(expected));
}

#[test]
fn length_non_numeric_bound_is_an_expression_error() {
    let error = call("length", json!({"value": "abc", "min": "few"})).unwrap_err();
    assert_that!(error.code()).is_equal_to(ErrorCode::ExpressionError);
}

#[rstest]
#[case::float_within(json!({"value": 42.5, "min": 0, "max": 100}), true)]
#[case::string_in_range(json!({"value": "12", "min": 10, "max": 20}), true)]
#[case::too_small(json!({"value": -5, "min": 0}), false)]
#[case::too_large(json!({"value": 150, "max": 100}), false)]
#[case::at_both_bounds(json!({"value": 7, "min": 7, "max": 7}), true)]
#[case::unparseable(json!({"value": "abc", "min": 0}), false)]
#[case::null(json!({"value": null, "max": 1}), false)]
fn numeric_rows_give_validity(#[case] args: Value, #[case] expected: bool) {
    assert_that!(call("numeric", args).unwrap()).is_equal_to(valid(expected));
}

#[test]
fn numeric_non_numeric_bound_is_an_error_whatever_the_value() {
    let error = call("numeric", json!({"value": "abc", "min": "few"})).unwrap_err();
    assert_that!(error.code()).is_equal_to(ErrorCode::ExpressionError);
}

#[rstest]
#[case::standard("user@example.com", true)]
#[case::short("a@b.co", true)]
#[case::subdomain("first.last@mail.example.org", true)]
#[case::no_domain("invalid-email", false)]
#[case::one_letter_tld("a@b.c", false)]
#[case::one_letter_tld_longer("test@test.c", false)]
#[case::space_in_local("a b@c.de", false)]
#[case::two_ats("a@b@c.de", false)]
#[case::empty_local("@c.de", false)]
#[case::empty_label("a@c..de", false)]
#[case::digit_tld("a@c.d1", false)]
#[case::non_ascii_local("é@c.de", false)]
#[case::inner_hyphen("a@b-c.de", true)]
#[case::label_starts_with_hyphen("a@-b.de", false)]
#[case::label_ends_with_hyphen("a@b-.de", false)]
fn email_rows_give_validity(#[case] value: &str, #[case] expected: bool) {
    let result = call("email", json!({ "value": value })).unwrap();
    assert_that!(result["valid"].as_bool()).is_equal_to(Some(expected));
}

#[test]
fn email_failure_names_its_code_and_message() {
    let result = call("email", json!({ "value": "invalid-email" })).unwrap();
    assert_that!(result).is_equal_to(json!({
        "valid": false,
        "code": "INVALID_EMAIL",
        "message": "Please enter a valid email address (e.g. user@example.com).",
    }));
}

#[test]
fn email_success_is_a_bare_valid_result() {
    let result = call("email", json!({ "value": "user@example.com" })).unwrap();
    assert_that!(result).is_equal_to(valid(true));
}

#[rstest]
#[case::matches("^[0-9]+$", "12345", true)]
#[case::mismatch("^[0-9]+$", "abc", false)]
#[case::searches("b", "abc", true)]
fn regex_rows_give_validity(#[case] pattern: &str, #[case] value: &str, #[case] expected: bool) {
    let result = call("regex", json!({ "pattern": pattern, "value": value }));
    assert_that!(result.unwrap()).is_equal_to(valid(expected));
}

#[rstest]
#[case::backreference("(a)\\1", "UNSUPPORTED_SYNTAX")]
#[case::nested_quantifier("(a+)+", "NESTED_QUANTIFIER")]
#[case::too_long(&"a".repeat(257), "PATTERN_TOO_LONG")]
fn regex_refused_pattern_returns_dialect_error(#[case] pattern: &str, #[case] code: &str) {
    let error = call("regex", json!({ "pattern": pattern, "value": "aa" })).unwrap_err();

    assert_that!(error.category()).is_equal_to(Category::Expression);
    assert_that!(error.to_string()).starts_with(code);
}

#[test]
fn regex_pattern_not_a_string_is_an_expression_error() {
    let error = call("regex", json!({ "pattern": 1, "value": "1" })).unwrap_err();
    assert_that!(error.code()).is_equal_to(ErrorCode::ExpressionError);
}

/// Every validator's failure, keyed by name: `{"valid": false}` and nothing else, except `email`.
#[rstest]
#[case::required("required", json!({"value": ""}))]
#[case::length("length", json!({"value": "ab", "min": 3}))]
#[case::numeric("numeric", json!({"value": "abc"}))]
#[case::regex("regex", json!({"value": "abc", "pattern": "^[0-9]+$"}))]
fn bare_validators_fail_as_valid_false_with_no_code_or_message(
    #[case] name: &str,
    #[case] args: Value,
) {
    let result = call(name, args).unwrap();

    assert_that!(result).is_equal_to(json!({"valid": false}));
    assert_that!(result.as_object().unwrap().len()).is_equal_to(1);
}

/// A check result as `(valid, code, message, severity)`.
type Shape = (bool, Option<String>, Option<String>, Severity);

/// Surface `s` whose `TextField` `f` holds `value` and carries one `check` rule; its validation.
fn field_results(value: &str, condition: &Value, message: Option<&str>) -> Vec<Shape> {
    let mut catalogs = CatalogSet::new();
    catalogs.insert(crate::fresh_catalog().unwrap()).unwrap();
    let mut registry = FunctionRegistry::new();
    functions(&mut registry, BasicOptions::default()).unwrap();
    let mut processor = MessageProcessor::new(catalogs, std::sync::Arc::new(FixedClock::default()))
        .with_nodes(true)
        .with_functions(registry);
    let mut rule = json!({"condition": condition});
    if let Some(message) = message {
        rule["message"] = json!(message);
    }
    let create = json!({"version": "1.0", "createSurface": {
        "surfaceId": "s", "catalogId": CATALOG_ID,
        "dataModel": {"v": value},
        "components": [{"id": "root", "component": "TextField", "label": "L",
            "value": {"@path": "/v"}, "checks": [rule]}]}});
    processor
        .handle(&AgentMessage::from_json(&create, &MessageLimits::default()).unwrap())
        .unwrap();
    let root = processor.root("s").unwrap();
    let node = processor.node("s", root).unwrap();
    let results = &node.validation.as_ref().unwrap().results;
    results
        .iter()
        .map(|r| (r.valid, r.code.clone(), r.message.clone(), r.severity))
        .collect()
}

fn email_condition() -> Value {
    json!({"@call": "email", "args": {"value": {"@path": "/v"}}})
}

#[test]
fn email_failure_without_a_rule_message_keeps_its_own_code_and_message() {
    let results = field_results("nope", &email_condition(), None);

    assert_that!(results).is_equal_to(vec![(
        false,
        Some("INVALID_EMAIL".to_owned()),
        Some("Please enter a valid email address (e.g. user@example.com).".to_owned()),
        Severity::Error,
    )]);
}

#[test]
fn email_failure_with_a_rule_message_keeps_the_code_and_the_rule_message_wins() {
    let results = field_results(
        "nope",
        &email_condition(),
        Some("Must be a valid email address."),
    );

    assert_that!(results).is_equal_to(vec![(
        false,
        Some("INVALID_EMAIL".to_owned()),
        Some("Must be a valid email address.".to_owned()),
        Severity::Error,
    )]);
}

#[rstest]
#[case::required("required", json!({"value": {"@path": "/v"}}), "")]
#[case::length("length", json!({"value": {"@path": "/v"}, "min": 3}), "ab")]
#[case::numeric("numeric", json!({"value": {"@path": "/v"}, "min": 0}), "abc")]
#[case::regex("regex", json!({"value": {"@path": "/v"}, "pattern": "^[0-9]+$"}), "abc")]
fn bare_validator_failure_surfaces_with_the_rule_message_and_no_code(
    #[case] name: &str,
    #[case] args: Value,
    #[case] value: &str,
) {
    let condition = json!({"@call": name, "args": args});

    let results = field_results(value, &condition, Some("Rule says no."));

    assert_that!(results).is_equal_to(vec![(
        false,
        None,
        Some("Rule says no.".to_owned()),
        Severity::Error,
    )]);
}
