use a2ui_runtime::RendererMessage;
use serde_json::{Map, json};
use speculoos::prelude::*;

use super::*;

fn expect(value: &Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

fn with_response() -> Outcome {
    let mut outcome = Outcome::default();
    outcome
        .outbound
        .push(RendererMessage::renderer_function_response(
            "f1",
            Ok(json!(1)),
        ));
    outcome
}

#[test]
fn a_non_invoke_step_leaves_other_messages_to_their_cases() {
    assert_that!(check(
        &with_response(),
        &[],
        &expect(&json!({})),
        false,
        "at"
    ))
    .is_ok();
}

#[test]
fn an_invoke_step_refuses_a_message_that_is_no_action() {
    let err = check(&with_response(), &[], &expect(&json!({})), true, "at").unwrap_err();
    assert_that!(err).contains("which no case expects");
}

#[test]
fn opened_reports_each_url_once_in_order() {
    let opened = Opened::default();
    opened.open("a");
    opened.open("b");
    assert_that!(opened.take().len()).is_equal_to(2);
    assert_that!(opened.take().is_empty()).is_true();
}

#[test]
fn an_event_without_context_expects_an_empty_one() {
    let wanted = wanted_event(&expect(&json!({"name": "n"})), "at").unwrap();
    assert_that!(wanted).is_equal_to(json!({"name": "n", "context": {}}));
}

#[test]
fn a_function_other_than_open_url_is_refused() {
    let err = wanted_function(&expect(&json!({"name": "other"})), "at").unwrap_err();
    assert_that!(err).contains("only `openUrl`");
}

#[test]
fn a_function_key_the_harness_does_not_read_is_refused() {
    let err = wanted_function(&expect(&json!({"name": "openUrl", "x": 1})), "at").unwrap_err();
    assert_that!(err).contains("Unknown key 'x'");
}

#[test]
fn events_and_functions_must_be_lists_of_mappings() {
    let list = |key: &str, value: Value| {
        check(
            &Outcome::default(),
            &[],
            &expect(&json!({ key: value })),
            true,
            "at",
        )
        .unwrap_err()
    };
    assert_that!(list("events", json!({}))).contains("`events` must be a list");
    assert_that!(list("functions", json!(1))).contains("`functions` must be a list");
    assert_that!(list("events", json!([1]))).contains("an entry of `events` is a mapping");
}
