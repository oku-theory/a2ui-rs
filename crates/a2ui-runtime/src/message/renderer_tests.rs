use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;
use crate::error::{EvalFailure, ProcessFailure};
use crate::{AgentMessage, MessageLimits};

/// The error reading `message` raises.
fn fault(message: &Value) -> Error {
    AgentMessage::from_json(message, &MessageLimits::default()).expect_err("an invalid message")
}

/// A value of `levels` nested objects, the innermost empty.
fn nested(levels: usize) -> Value {
    let mut value = json!({});
    for _ in 1..levels {
        value = json!({"a": value});
    }
    value
}

#[test]
fn validation_error_without_surface_writes_empty_ids() {
    let error = fault(&json!({"version": "1.0", "deleteSurface": {}}));

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {
            "code": "VALIDATION_FAILED",
            "message": error.to_string(),
            "surfaceId": "",
            "path": "/surfaceId",
        },
    }));
}

#[test]
fn validation_error_with_surface_and_path() {
    let error = fault(&json!({"version": "1.0",
        "updateDataModel": {"surfaceId": "main", "path": "not_a_pointer", "value": 1}}));

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {
            "code": "VALIDATION_FAILED",
            "message": error.to_string(),
            "surfaceId": "main",
            "path": "/path",
        },
    }));
}

#[test]
fn envelope_error_writes_empty_path() {
    let error = fault(&json!({"createSurface": {"surfaceId": "s1"}}));

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {
            "code": "VALIDATION_FAILED",
            "message": error.to_string(),
            "surfaceId": "",
            "path": "",
        },
    }));
}

#[test]
fn function_call_error_writes_only_function_call_id() {
    let error = fault(&json!({"version": "1.0",
        "callRendererFunction": {"functionCallId": "call-err-1"}}));

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {
            "code": "INVALID_FUNCTION_CALL",
            "message": error.to_string(),
            "functionCallId": "call-err-1",
        },
    }));
}

#[test]
fn data_error_writes_only_surface_id() {
    let error = fault(&json!({"version": "1.0",
        "updateDataModel": {"surfaceId": "main", "path": "/__proto__/x", "value": 1}}));

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {
            "code": "DATA_ERROR",
            "message": error.to_string(),
            "surfaceId": "main",
        },
    }));
}

#[test]
fn recursion_error_writes_only_surface_id() {
    let error = fault(&json!({"version": "1.0",
        "createSurface": {"surfaceId": "main", "dataModel": nested(51)}}));

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {
            "code": "RECURSION_LIMIT_EXCEEDED",
            "message": error.to_string(),
            "surfaceId": "main",
        },
    }));
}

/// The error `MessageProcessor` raises on the last of `messages`, with no catalog loaded.
fn processed(messages: &[Value]) -> Error {
    let mut processor = crate::MessageProcessor::new(
        crate::CatalogSet::new(),
        std::sync::Arc::new(crate::FixedClock::default()),
    );
    let limits = MessageLimits::default();
    let (last, first) = messages.split_last().expect("one message at least");
    for message in first {
        processor
            .handle(&AgentMessage::from_json(message, &limits).unwrap())
            .unwrap();
    }
    processor
        .handle(&AgentMessage::from_json(last, &limits).unwrap())
        .expect_err("a refused message")
}

#[test]
fn integrity_error_writes_only_surface_id() {
    let create = json!({"version": "1.0", "createSurface": {"surfaceId": "main"}});
    let error = processed(&[create.clone(), create]);

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {
            "code": "INTEGRITY_ERROR",
            "message": "Surface 'main' already exists",
            "surfaceId": "main",
        },
    }));
}

#[test]
fn catalog_not_found_writes_only_surface_id() {
    let error = processed(&[json!({"version": "1.0",
        "createSurface": {"surfaceId": "main", "catalogId": "missing-catalog"}})]);

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {
            "code": "CATALOG_NOT_FOUND",
            "message": "Catalog not found: missing-catalog",
            "surfaceId": "main",
        },
    }));
}

#[test]
fn unallowed_parent_writes_the_validation_shape() {
    let catalog = crate::Catalog::from_json(
        &json!({"catalogId": "custom", "protocolVersion": "1.0", "components": {
            "ColumnHeader": {"type": "object", "allowedParents": ["Column"]}}}),
        None,
        None,
    )
    .unwrap();
    let mut catalogs = crate::CatalogSet::new();
    catalogs.insert(catalog).unwrap();
    let mut processor =
        crate::MessageProcessor::new(catalogs, std::sync::Arc::new(crate::FixedClock::default()));
    let create = json!({"version": "1.0", "createSurface": {"surfaceId": "s1",
        "catalogId": "custom", "components": [{"id": "root", "component": "ColumnHeader"}]}});
    let message = AgentMessage::from_json(&create, &MessageLimits::default()).unwrap();

    let error = processor.handle(&message).unwrap_err();

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {
            "code": "UNALLOWED_PARENT",
            "message": "Component 'root' (ColumnHeader) cannot be placed under parent 'Surface' \
                        (Surface). Allowed parents: ['Column'].",
            "surfaceId": "s1",
            "path": "/components/0",
        },
    }));
}

/// The action a button press reports.
fn press() -> ActionMessage {
    ActionMessage {
        name: "submit".to_owned(),
        user_message: None,
        surface_id: "main".to_owned(),
        source_component_id: "btn".to_owned(),
        timestamp: "2026-12-05T10:00:00Z".to_owned(),
        context: json!({"id": 7}).as_object().cloned().unwrap_or_default(),
        extensions: None,
    }
}

#[test]
fn action_without_optional_fields_writes_the_required_ones() {
    assert_that!(RendererMessage::action(&press()).to_json()).is_equal_to(json!({
        "version": "1.0",
        "action": {
            "name": "submit",
            "surfaceId": "main",
            "sourceComponentId": "btn",
            "timestamp": "2026-12-05T10:00:00Z",
            "context": {"id": 7},
        },
    }));
}

#[test]
fn action_with_user_message_and_extensions_writes_both() {
    let action = ActionMessage {
        user_message: Some("Sent".to_owned()),
        extensions: json!({"x_trace": "t1"}).as_object().cloned(),
        ..press()
    };

    assert_that!(RendererMessage::action(&action).to_json()).is_equal_to(json!({
        "version": "1.0",
        "action": {
            "name": "submit",
            "userMessage": "Sent",
            "surfaceId": "main",
            "sourceComponentId": "btn",
            "timestamp": "2026-12-05T10:00:00Z",
            "context": {"id": 7},
            "metadata": {"extensions": {"x_trace": "t1"}},
        },
    }));
}

#[test]
fn call_agent_function_carries_surface_id_and_call() {
    let call = json!({"@call": "lookup", "catalogId": "c", "args": {"q": "a"}});
    let call = call.as_object().cloned().unwrap_or_default();

    assert_that!(RendererMessage::call_agent_function("main", "a2ui-1", &call).to_json())
        .is_equal_to(json!({
            "version": "1.0",
            "callAgentFunction": {
                "surfaceId": "main",
                "functionCallId": "a2ui-1",
                "callFunction": {"@call": "lookup", "catalogId": "c", "args": {"q": "a"}},
            },
        }));
}

#[rstest]
#[case::value(Ok(json!({"n": 1})), json!({"functionCallId": "c1", "value": {"n": 1}}))]
#[case::null_value(Ok(Value::Null), json!({"functionCallId": "c1", "value": null}))]
#[case::error(
    Err(("EXECUTION_ERROR", "boom")),
    json!({"functionCallId": "c1", "error": {"code": "EXECUTION_ERROR", "message": "boom"}})
)]
fn renderer_function_response_value_xor_error(
    #[case] result: Result<Value, (&str, &str)>,
    #[case] body: Value,
) {
    assert_that!(RendererMessage::renderer_function_response("c1", result).to_json())
        .is_equal_to(json!({"version": "1.0", "rendererFunctionResponse": body}));
}

/// A fresh error of the kind `code` names.
fn raised(code: ErrorCode) -> Error {
    match code {
        ErrorCode::ExecutionError => EvalFailure::Execution.into(),
        ErrorCode::InvalidAction => ProcessFailure::InvalidAction {
            reason: "Action has no name".into(),
        }
        .into(),
        ErrorCode::UnknownComponentType => ProcessFailure::UnknownComponentType {
            id: "w".into(),
            kind: "Widget".into(),
        }
        .into(),
        other => panic!("no error to raise for {other:?}"),
    }
}

#[rstest]
#[case::execution(ErrorCode::ExecutionError)]
#[case::invalid_action(ErrorCode::InvalidAction)]
#[case::unknown_component_type(ErrorCode::UnknownComponentType)]
fn error_message_for_generic_codes_names_surface_else_call(#[case] code: ErrorCode) {
    let with_surface = raised(code).with_surface("main");
    let with_call = raised(code).with_function_call("c9");

    assert_that!(RendererMessage::error(&with_surface).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {"code": code.as_str(), "message": with_surface.to_string(),
            "surfaceId": "main"},
    }));
    assert_that!(RendererMessage::error(&with_call).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {"code": code.as_str(), "message": with_call.to_string(),
            "functionCallId": "c9"},
    }));
}

#[test]
fn error_message_naming_surface_and_call_keeps_the_surface() {
    let error = raised(ErrorCode::ExecutionError)
        .with_surface("main")
        .with_function_call("c9");

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {"code": "EXECUTION_ERROR", "message": error.to_string(),
            "surfaceId": "main"},
    }));
}

#[test]
fn error_message_naming_neither_writes_an_empty_surface_id() {
    let error = raised(ErrorCode::InvalidAction);

    assert_that!(RendererMessage::error(&error).to_json()).is_equal_to(json!({
        "version": "1.0",
        "error": {"code": "INVALID_ACTION", "message": error.to_string(), "surfaceId": ""},
    }));
}
