use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use crate::processor::host_support::{
    answer, call_message, echo, failure, host, lookup, message, sent,
};

const FIXED: &str = "An error occurred during function execution.";

/// The ids of the `rendererFunctionResponse`s `outcome` sends, in order.
fn responded(outcome: &crate::Outcome) -> Vec<Value> {
    sent(outcome)
        .iter()
        .map(|m| m["rendererFunctionResponse"]["functionCallId"].clone())
        .collect()
}

/// A value holding two distinct calls to the agent, `lookup(x)` and `lookup(y)`.
fn two_calls() -> Value {
    echo(json!({"a": lookup("x"), "b": lookup("y")}))
}

#[test]
fn rpc_failing_argument_after_a_sent_call_sends_nothing_to_the_agent() {
    let mut host = host();
    let boom = json!({"@call": "boom", "catalogId": "f"});

    let outcome = host
        .processor
        .handle(&call_message(
            "k1",
            Some("main"),
            echo(json!({"a": lookup("x"), "b": boom})),
        ))
        .unwrap();
    let late = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    let messages = sent(&outcome);
    assert_that!(messages).has_length(1);
    assert_that!(messages[0]["rendererFunctionResponse"]["error"]["message"])
        .is_equal_to(json!(FIXED));
    assert_that!(host.processor.calls.in_flight()).is_equal_to(0);
    assert_that!(late.outbound).is_empty();
    assert_that!(late.settled).is_empty();
}

#[test]
fn rpc_run_past_the_cap_leaves_no_call_behind_and_the_first_run_still_answers() {
    let mut host = host();
    host.processor = host
        .processor
        .with_state_limits(crate::StateLimits::default().with_max_pending_calls(1));
    host.processor
        .handle(&call_message("k1", Some("main"), echo(lookup("x"))))
        .unwrap();
    host.processor
        .handle(&call_message("k2", Some("main"), echo(lookup("x"))))
        .unwrap();

    let outcome = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(responded(&outcome)).is_equal_to(vec![json!("k1")]);
    assert_that!(host.processor.calls.in_flight()).is_equal_to(0);
}

#[test]
fn rpc_run_waiting_on_two_calls_answers_once_after_both() {
    let mut host = host();
    host.processor
        .handle(&call_message("k1", Some("main"), two_calls()))
        .unwrap();

    let first = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();
    let second = host.processor.handle(&answer("a2ui-2", json!(2))).unwrap();

    assert_that!(sent(&first)).is_empty();
    assert_that!(responded(&second)).is_equal_to(vec![json!("k1")]);
}

#[rstest]
#[case::agent_error(false)]
#[case::timeout(true)]
fn rpc_run_whose_call_ends_badly_answers_once_and_ignores_the_sibling(#[case] timeout: bool) {
    let mut host = host();
    host.processor = host.processor.with_default_timeout_ms(50);
    host.processor
        .handle(&call_message("k1", Some("main"), two_calls()))
        .unwrap();

    let ended = if timeout {
        host.clock.advance(50);
        host.processor.expire()
    } else {
        host.processor
            .handle(&failure("a2ui-1", "E", "no"))
            .unwrap()
    };
    let sibling = host.processor.handle(&answer("a2ui-2", json!(2))).unwrap();

    assert_that!(responded(&ended)).is_equal_to(vec![json!("k1")]);
    assert_that!(sent(&ended)[0]["rendererFunctionResponse"]["error"]["message"])
        .is_equal_to(json!(FIXED));
    assert_that!(sent(&sibling)).is_empty();
    assert_that!(host.processor.runs.is_empty()).is_true();
}

#[test]
fn rpc_cancelling_one_surface_drops_only_its_runs() {
    let mut host = host();
    host.processor
        .handle(&call_message("k1", Some("main"), echo(lookup("x"))))
        .unwrap();
    host.processor
        .handle(&call_message("k2", Some("other"), echo(lookup("y"))))
        .unwrap();
    host.processor
        .handle(&call_message("k3", None, echo(lookup("z"))))
        .unwrap();

    let cancelled = host.processor.cancel_surface_calls("main");
    let other = host.processor.handle(&answer("a2ui-2", json!(2))).unwrap();
    let late = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(sent(&cancelled)).is_empty();
    assert_that!(responded(&other)).is_equal_to(vec![json!("k2")]);
    assert_that!(sent(&late)).is_empty();
    assert_that!(host.processor.runs).has_length(1);
}

#[test]
fn rpc_deleting_a_surface_answers_nothing_for_its_runs() {
    let mut host = host();
    host.processor
        .handle(&call_message("k1", Some("main"), echo(lookup("x"))))
        .unwrap();

    let outcome = host
        .processor
        .handle(&message(
            json!({"version": "1.0", "deleteSurface": {"surfaceId": "main"}}),
        ))
        .unwrap();

    assert_that!(outcome.outbound).is_empty();
    assert_that!(host.processor.runs.is_empty()).is_true();
}

#[rstest]
#[case::surface_before_catalog(Some("nope"), "nope", "ghost", "Surface not found")]
#[case::catalog_before_function(Some("main"), "nope", "nope", "Catalog not found")]
#[case::protocol_before_function(Some("main"), "patched", "nope", "protocol version")]
fn rpc_checks_run_in_protocol_order(
    #[case] surface: Option<&str>,
    #[case] catalog: &str,
    #[case] function: &str,
    #[case] expected: &str,
) {
    let mut host = host();
    let call = json!({"@call": function, "catalogId": catalog, "args": {}});

    let outcome = host
        .processor
        .handle(&call_message("k1", surface, call))
        .unwrap();

    let message = sent(&outcome)[0]["rendererFunctionResponse"]["error"]["message"].clone();
    assert_that!(message.as_str().unwrap_or_default().contains(expected)).is_true();
}

#[test]
fn rpc_caller_check_comes_before_the_arguments() {
    let mut host = host();
    let call = json!({"@call": "echo", "catalogId": "e", "args": lookup("x")});

    let outcome = host
        .processor
        .handle(&call_message("k1", None, call))
        .unwrap();

    let message = sent(&outcome)[0]["rendererFunctionResponse"]["error"]["message"].clone();
    assert_that!(
        message
            .as_str()
            .unwrap_or_default()
            .contains("rendererOnly")
    )
    .is_true();
    assert_that!(host.processor.calls.in_flight()).is_equal_to(0);
}

#[test]
fn rpc_function_needing_activation_is_refused_to_the_agent() {
    let mut host = host();
    let call = json!({"@call": "open", "catalogId": "c", "args": {}});

    let outcome = host
        .processor
        .handle(&call_message("k1", None, call))
        .unwrap();

    let body = sent(&outcome)[0]["rendererFunctionResponse"]["error"].clone();
    assert_that!(body["code"]).is_equal_to(json!("INVALID_FUNCTION_CALL"));
    assert_that!(
        body["message"]
            .as_str()
            .unwrap_or_default()
            .contains("rendererOnly")
    )
    .is_true();
}
