use a2ui_runtime::{AgentMessage, MessageLimits};
use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;

fn error_of(message: Value) -> a2ui_runtime::Error {
    AgentMessage::from_json(&message, &MessageLimits::default()).unwrap_err()
}

fn call_err_1() -> a2ui_runtime::Error {
    error_of(json!({"version": "1.0", "callRendererFunction": {"functionCallId": "call-err-1"}}))
}

fn deep(depth: usize) -> Value {
    (0..depth).fold(json!("x"), |inner, _| json!({"a": inner}))
}

#[test]
fn renderer_error_matches_expected() {
    let expected = json!({"version": "1.0", "error": {
        "code": "INVALID_FUNCTION_CALL", "functionCallId": "call-err-1",
        "message": "callFunction"}});
    assert_that!(check_renderer_error(&call_err_1(), &expected, "here")).is_ok();
}

#[rstest]
#[case::missing_version(json!({"createSurface": {"surfaceId": "s1", "catalogId": "c"}}))]
#[case::empty_delete(json!({"version": "1.0", "deleteSurface": {}}))]
#[case::call_err_1(json!({"version": "1.0",
    "callRendererFunction": {"functionCallId": "call-err-1"}}))]
#[case::deep_component(json!({"version": "1.0", "updateComponents": {
    "surfaceId": "s1", "components": [{"id": "root", "component": "Text", "text": deep(51)}]}}))]
fn renderer_error_validates_against_upstream_schema(#[case] message: Value) {
    let err = error_of(message);
    assert_that!(check_renderer_error(
        &err,
        &json!({"version": "1.0"}),
        "here"
    ))
    .is_ok();
}

#[rstest]
#[case::code(json!({"code": "DATA_ERROR"}), "code")]
#[case::function_call_id(json!({"functionCallId": "other"}), "functionCallId")]
#[case::message(json!({"message": "nothing like this"}), "message")]
#[case::path(json!({"path": "/x"}), "path")]
fn renderer_error_mismatch_names_the_field(#[case] error: Value, #[case] key: &str) {
    let expected = json!({"version": "1.0", "error": error});
    let result = check_renderer_error(&call_err_1(), &expected, "here");
    assert_that!(result.unwrap_err()).contains(key);
}

#[test]
fn renderer_error_unknown_key_fails() {
    let expected = json!({"version": "1.0", "error": {"surprise": 1}});
    let result = check_renderer_error(&call_err_1(), &expected, "here");
    assert_that!(result.unwrap_err()).contains("Unknown key 'surprise'");
}

fn object(value: Value) -> serde_json::Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// An action carrying every field.
fn full_action() -> a2ui_runtime::ActionMessage {
    a2ui_runtime::ActionMessage {
        name: "submit".to_owned(),
        user_message: Some("Sent".to_owned()),
        surface_id: "main".to_owned(),
        source_component_id: "btn".to_owned(),
        timestamp: "2026-12-05T10:00:00Z".to_owned(),
        context: object(json!({"id": 7})),
        extensions: Some(object(json!({"x_trace": "t1"}))),
    }
}

#[rstest]
#[case::action(a2ui_runtime::RendererMessage::action(&full_action()))]
#[case::minimal_action(a2ui_runtime::RendererMessage::action(&a2ui_runtime::ActionMessage {
    user_message: None,
    extensions: None,
    ..full_action()
}))]
#[case::call_agent_function(a2ui_runtime::RendererMessage::call_agent_function(
    "main",
    "a2ui-1",
    &object(json!({"@call": "lookup", "catalogId": "c", "args": {"q": "a"}})),
))]
#[case::call_without_args(a2ui_runtime::RendererMessage::call_agent_function(
    "main",
    "a2ui-1",
    &object(json!({"@call": "lookup"})),
))]
#[case::response_null(a2ui_runtime::RendererMessage::renderer_function_response(
    "c1",
    Ok(json!(null)),
))]
#[case::response_value(a2ui_runtime::RendererMessage::renderer_function_response(
    "c1",
    Ok(json!({"n": [1, 2]})),
))]
#[case::response_error(a2ui_runtime::RendererMessage::renderer_function_response(
    "c1",
    Err(("EXECUTION_ERROR", "boom")),
))]
fn renderer_message_constructors_validate_against_upstream_schema(
    #[case] message: a2ui_runtime::RendererMessage,
) {
    assert_that!(validate_renderer_message(&message.to_json())).is_ok();
}

#[rstest]
#[case::no_value_nor_error(
    json!({"version": "1.0", "rendererFunctionResponse": {"functionCallId": "c1"}}),
    "oneOf"
)]
#[case::action_without_name(
    json!({"version": "1.0", "action": {"surfaceId": "main", "sourceComponentId": "b",
        "timestamp": "2026-12-05T10:00:00Z", "context": {}}}),
    "\"name\" is a required property"
)]
#[case::call_with_non_object_args(
    json!({"version": "1.0", "callAgentFunction": {"surfaceId": "main",
        "functionCallId": "a2ui-1", "callFunction": {"@call": "f", "args": 3}}}),
    "3"
)]
fn invalid_renderer_message_is_refused_with_a_reason(#[case] message: Value, #[case] reason: &str) {
    let error = validate_renderer_message(&message).unwrap_err();

    assert_that!(error).contains("is invalid");
    assert_that!(error).contains(reason);
}
