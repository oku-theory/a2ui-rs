use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use crate::processor::host_support::{
    Host, answer, call_message, echo, failure, host, lookup, only_response, sent,
};
use crate::{AgentMessage, ErrorCode, MessageLimits, Pointer};

const FIXED: &str = "An error occurred during function execution.";

/// What the host answers `call` on `surface` with, run without a user activation.
fn respond(host: &mut Host, surface: Option<&str>, call: Value) -> Value {
    let outcome = host
        .processor
        .handle(&call_message("k1", surface, call))
        .unwrap();
    only_response(&outcome)
}

/// A response carrying the error `code` and `message`.
fn error_response(code: &str, message: &str) -> Value {
    json!({"functionCallId": "k1", "error": {"code": code, "message": message}})
}

#[test]
fn rpc_success_returns_value_response() {
    let mut host = host();

    let response = respond(&mut host, Some("main"), echo(json!(7)));

    assert_that!(response).is_equal_to(json!({
        "functionCallId": "k1",
        "value": {"catalog": "c", "value": 7},
    }));
}

#[test]
fn rpc_void_function_returns_null_response() {
    let mut host = host();
    let call = json!({"@call": "ping", "catalogId": "f"});

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response).is_equal_to(json!({"functionCallId": "k1", "value": null}));
}

#[test]
fn rpc_renderer_only_function_is_refused() {
    let mut host = host();
    let call = json!({"@call": "echo", "catalogId": "e", "args": {"value": 1}});

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response).is_equal_to(error_response(
        "INVALID_FUNCTION_CALL",
        "Function 'echo' cannot be called by agent (allowedCallers is rendererOnly).",
    ));
}

#[test]
fn rpc_agent_only_function_is_allowed() {
    let mut host = host();
    let call = json!({"@call": "secret", "catalogId": "c"});

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response).is_equal_to(json!({"functionCallId": "k1", "value": "secret"}));
}

#[rstest]
#[case::without_it(false, error_response("EXECUTION_ERROR", FIXED))]
#[case::with_it(true, json!({"functionCallId": "k1", "value": {"catalog": "c", "value": "opened"}}))]
fn rpc_activation_reaches_a_nested_renderer_call(
    #[case] activation: bool,
    #[case] expected: Value,
) {
    let mut host = host();
    let call = echo(json!({"@call": "open"}));

    let outcome = host
        .processor
        .handle_with_activation(&call_message("k1", Some("main"), call), activation)
        .unwrap();

    assert_that!(only_response(&outcome)).is_equal_to(expected);
}

#[rstest]
#[case::surface(Some("nowhere"), echo(json!(1)), "Surface not found: nowhere")]
#[case::catalog(
    Some("main"),
    json!({"@call": "echo", "catalogId": "zzz"}),
    "Catalog not found: zzz"
)]
#[case::function(
    Some("main"),
    json!({"@call": "nosuch", "catalogId": "c"}),
    "Function not found: nosuch"
)]
#[case::declared_but_unimplemented(
    Some("main"),
    json!({"@call": "ghost", "catalogId": "c"}),
    "Function not found: ghost"
)]
fn rpc_unknown_target_is_invalid_function_call(
    #[case] surface: Option<&str>,
    #[case] call: Value,
    #[case] message: &str,
) {
    let mut host = host();

    let response = respond(&mut host, surface, call);

    assert_that!(response).is_equal_to(error_response("INVALID_FUNCTION_CALL", message));
}

#[test]
fn rpc_invalid_args_schema_is_invalid_function_call_naming_the_violation() {
    let mut host = host();
    let call = json!({"@call": "typed", "catalogId": "f", "args": {"n": "three"}});

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response["error"]["code"]).is_equal_to(json!("INVALID_FUNCTION_CALL"));
    let message = response["error"]["message"].as_str().unwrap_or_default();
    assert_that!(message).starts_with("Invalid arguments for function 'typed': ");
    assert_that!(message).contains("/n");
}

#[test]
fn rpc_args_get_their_schema_defaults() {
    let mut host = host();
    let call = json!({"@call": "typed", "catalogId": "f", "args": {"n": 2}});

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response["value"]).is_equal_to(json!({"n": 2, "m": 5}));
}

#[test]
fn rpc_protocol_version_mismatch_is_invalid_function_call() {
    let mut host = host();
    let call = json!({"@call": "echo", "catalogId": "patched"});

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response).is_equal_to(error_response(
        "INVALID_FUNCTION_CALL",
        "catalog 'patched' protocol version '1.0.1' does not match message protocol version",
    ));
}

#[test]
fn rpc_function_failure_is_execution_error_with_fixed_text() {
    let mut host = host();
    let call = json!({"@call": "boom", "catalogId": "f"});

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response).is_equal_to(error_response("EXECUTION_ERROR", FIXED));
}

#[test]
fn rpc_write_attempt_is_execution_error_with_fixed_text() {
    let mut host = host();
    let call = json!({"@call": "store", "catalogId": "c", "args": {"path": "/n", "value": 9}});

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response).is_equal_to(error_response("EXECUTION_ERROR", FIXED));
    let model = host.processor.surface("main").unwrap().data_model();
    assert_that!(model.get(&Pointer::parse("/n").unwrap())).is_equal_to(Some(&json!(3)));
}

#[test]
fn rpc_index_at_root_is_execution_error_naming_index() {
    let mut host = host();
    let call = echo(json!({"@call": "@index"}));

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response["error"]["code"]).is_equal_to(json!("EXECUTION_ERROR"));
    assert_that!(response["error"]["message"].as_str().unwrap_or_default()).contains("index");
}

#[test]
fn rpc_failed_argument_is_execution_error_with_fixed_text() {
    let mut host = host();
    let call = echo(json!({"@path": "/__proto__"}));

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response).is_equal_to(error_response("EXECUTION_ERROR", FIXED));
}

#[test]
fn rpc_with_surface_resolves_path_and_nested_call() {
    let mut host = host();
    let call = echo(json!({"name": {"@path": "/name"}, "site": {"@call": "site"}}));

    let response = respond(&mut host, Some("main"), call);

    assert_that!(response["value"]["value"]).is_equal_to(json!({"name": "Ada", "site": "c"}));
}

#[test]
fn rpc_format_string_arg_inherits_the_calls_catalog() {
    let mut host = host();
    let call = json!({"@call": "fmt", "catalogId": "c", "args": {"value": "${site()}"}});

    let response = respond(&mut host, Some("other"), call);

    assert_that!(response).is_equal_to(json!({"functionCallId": "k1", "value": "c"}));
}

#[test]
fn rpc_without_surface_reads_empty_model() {
    let mut host = host();
    let call = echo(json!({"name": {"@path": "/name"}}));

    let response = respond(&mut host, None, call);

    assert_that!(response["value"]["value"]).is_equal_to(json!({"name": null}));
}

#[rstest]
#[case::missing_call_function(json!({"functionCallId": "k1"}))]
#[case::missing_catalog_id(json!({"functionCallId": "k1", "callFunction": {"@call": "echo"}}))]
#[case::non_object_args(json!({"functionCallId": "k1", "callFunction": {
    "@call": "echo", "catalogId": "c", "args": 3}}))]
fn rpc_envelope_fault_is_err_with_call_id(#[case] body: Value) {
    let message = json!({"version": "1.0", "callRendererFunction": body});

    let error = AgentMessage::from_json(&message, &MessageLimits::default()).unwrap_err();

    assert_that!(error.code()).is_equal_to(ErrorCode::InvalidFunctionCall);
    assert_that!(error.function_call_id()).is_equal_to(Some("k1"));
}

#[test]
fn rpc_args_that_route_wait_then_respond() {
    let mut host = host();
    let call = call_message("k1", Some("main"), echo(lookup("x")));

    let waiting = host.processor.handle(&call).unwrap();
    let answered = host
        .processor
        .handle(&answer("a2ui-1", json!("found")))
        .unwrap();

    let messages = sent(&waiting);
    assert_that!(messages).has_length(1);
    assert_that!(messages[0]["callAgentFunction"]["functionCallId"]).is_equal_to(json!("a2ui-1"));
    assert_that!(messages[0]["callAgentFunction"]["surfaceId"]).is_equal_to(json!("main"));
    assert_that!(waiting.errors).is_empty();
    let responses = sent(&answered);
    assert_that!(responses).has_length(1);
    assert_that!(responses[0]["rendererFunctionResponse"])
        .is_equal_to(json!({"functionCallId": "k1", "value": {"catalog": "c", "value": "found"}}));
    assert_that!(answered.settled).has_length(1);
}

#[test]
fn rpc_args_waiting_on_one_shared_call_all_respond_when_it_answers() {
    let mut host = host();
    let first = host
        .processor
        .handle(&call_message("k1", Some("main"), echo(lookup("x"))))
        .unwrap();
    let second = host
        .processor
        .handle(&call_message("k2", Some("main"), echo(lookup("x"))))
        .unwrap();

    let answered = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(sent(&first)).has_length(1);
    assert_that!(sent(&second)).is_empty();
    let ids: Vec<Value> = sent(&answered)
        .iter()
        .map(|m| m["rendererFunctionResponse"]["functionCallId"].clone())
        .collect();
    assert_that!(ids).is_equal_to(vec![json!("k1"), json!("k2")]);
}

#[rstest]
#[case::agent_error(failure("a2ui-1", "E", "no"))]
#[case::timeout_after_the_deadline(answer("zzz", json!(0)))]
fn rpc_args_whose_call_fails_respond_with_execution_error(#[case] message: AgentMessage) {
    let mut host = host();
    host.processor = host.processor.with_default_timeout_ms(50);
    host.processor
        .handle(&call_message("k1", Some("main"), echo(lookup("x"))))
        .unwrap();

    let ended = if matches!(&message, AgentMessage::AgentFunctionResponse(r) if r.function_call_id() == "a2ui-1")
    {
        host.processor.handle(&message).unwrap()
    } else {
        host.clock.advance(50);
        host.processor.expire()
    };

    let responses = sent(&ended);
    assert_that!(responses).has_length(1);
    assert_that!(responses[0]["rendererFunctionResponse"])
        .is_equal_to(error_response("EXECUTION_ERROR", FIXED));
}

#[test]
fn rpc_args_depending_on_a_second_call_wait_again() {
    let mut host = host();
    let nested = json!({"@call": "lookup", "catalogId": "c", "args": {"q": lookup("x")}});

    let first = host
        .processor
        .handle(&call_message("k1", Some("main"), echo(nested)))
        .unwrap();
    let second = host
        .processor
        .handle(&answer("a2ui-1", json!("y")))
        .unwrap();
    let third = host
        .processor
        .handle(&answer("a2ui-2", json!("z")))
        .unwrap();

    assert_that!(sent(&first)).has_length(1);
    let asked = sent(&second);
    assert_that!(asked).has_length(1);
    assert_that!(asked[0]["callAgentFunction"]["callFunction"]["args"])
        .is_equal_to(json!({"n": 5, "q": "y"}));
    assert_that!(sent(&third)[0]["rendererFunctionResponse"]["value"]["value"])
        .is_equal_to(json!("z"));
}

#[test]
fn rpc_parked_past_the_cap_is_answered_with_the_limit() {
    let mut host = host();
    host.processor = host
        .processor
        .with_state_limits(crate::StateLimits::default().with_max_pending_calls(1));
    host.processor
        .handle(&call_message("k1", Some("main"), echo(lookup("x"))))
        .unwrap();

    let outcome = host
        .processor
        .handle(&call_message("k2", Some("main"), echo(lookup("x"))))
        .unwrap();

    let responses = sent(&outcome);
    assert_that!(responses).has_length(1);
    assert_that!(responses[0]["rendererFunctionResponse"]["error"]["message"])
        .is_equal_to(json!("pending calls limit of 1 exceeded"));
}
