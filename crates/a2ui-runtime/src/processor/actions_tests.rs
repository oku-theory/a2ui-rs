use serde_json::{Map, Value, json};
use speculoos::prelude::*;

use crate::processor::host_support::{Host, answer, host, lookup, message, sent};
use crate::{ActionScope, Category, ErrorCode, Gesture, Outcome, Pointer};

/// The action `{"event": ...}` named `go` with `context`.
pub(super) fn event(context: Value) -> Value {
    json!({"event": {"name": "go", "context": context}})
}

/// A call to `store` of catalog `c`, writing `value` at `path`.
pub(super) fn store(path: &str, value: Value) -> Value {
    json!({"@call": "store", "args": {"path": path, "value": value}})
}

/// A call to the failing `boom` of catalog `f`.
pub(super) fn boom() -> Value {
    json!({"@call": "boom", "catalogId": "f"})
}

/// A call to `open`, which needs a user activation.
pub(super) fn open() -> Value {
    json!({"@call": "open"})
}

/// Dispatches `action` from component `btn` of `main` with a user gesture.
pub(super) fn fire(host: &mut Host, action: &Value) -> Outcome {
    host.processor
        .dispatch_action(
            "main",
            "btn",
            action,
            ActionScope::default(),
            Gesture::user(),
        )
        .unwrap()
}

/// The `action` bodies `outcome` sends.
pub(super) fn actions(outcome: &Outcome) -> Vec<Value> {
    sent(outcome)
        .iter()
        .filter_map(|m| m.get("action").cloned())
        .collect()
}

/// The `callAgentFunction` bodies `outcome` sends.
pub(super) fn asked(outcome: &Outcome) -> Vec<Value> {
    sent(outcome)
        .iter()
        .filter_map(|m| m.get("callAgentFunction").cloned())
        .collect()
}

/// The data model of `main` at `path`.
pub(super) fn data(host: &Host, path: &str) -> Option<Value> {
    host.processor
        .surface("main")
        .unwrap()
        .data_model()
        .get(&Pointer::parse(path).unwrap())
        .cloned()
}

/// Writes `value` at the root of `main`'s data model.
pub(super) fn seed(host: &mut Host, value: Value) {
    host.processor
        .handle(&message(json!({"version": "1.0", "updateDataModel": {
            "surfaceId": "main", "path": "/", "value": value}})))
        .unwrap();
}

#[test]
fn dispatch_action_event_sends_the_action_message() {
    let mut host = host();

    let outcome = fire(
        &mut host,
        &json!({"event": {"name": "go", "userMessage": "hi", "context": {"k": 1}}}),
    );

    assert_that!(sent(&outcome)).is_equal_to(vec![json!({"version": "1.0", "action": {
        "name": "go", "userMessage": "hi", "surfaceId": "main", "sourceComponentId": "btn",
        "timestamp": "1970-01-01T00:00:01.000Z", "context": {"k": 1}}})]);
    assert_that!(outcome.errors).is_empty();
}

#[test]
fn dispatch_action_event_resolves_a_path_in_the_context() {
    let mut host = host();

    let outcome = fire(&mut host, &event(json!({"who": {"@path": "/name"}})));

    assert_that!(actions(&outcome)[0]["context"]).is_equal_to(json!({"who": "Ada"}));
}

#[test]
fn dispatch_action_event_resolves_a_relative_path_in_the_scope() {
    let mut host = host();
    seed(
        &mut host,
        json!({"items": [{"label": "a"}, {"label": "b"}]}),
    );
    let scope = ActionScope::new(Pointer::parse("/items/1").unwrap(), Some(1));

    let outcome = host
        .processor
        .dispatch_action(
            "main",
            "row",
            &event(json!({"label": {"@path": "label"}})),
            scope,
            Gesture::user(),
        )
        .unwrap();

    assert_that!(actions(&outcome)[0]["context"]).is_equal_to(json!({"label": "b"}));
}

#[test]
fn dispatch_action_event_reads_index_from_the_scope_and_keeps_escaped_paths_literal() {
    let mut host = host();
    let scope = ActionScope::new(Pointer::parse("/items/2").unwrap(), Some(2));

    let outcome = host
        .processor
        .dispatch_action(
            "main",
            "row",
            &event(json!({
                "a": {"@call": "@index"},
                "b": {"@call": "@index", "args": {"offset": 1}},
                "c": {"@@path": "/name"}
            })),
            scope,
            Gesture::user(),
        )
        .unwrap();

    assert_that!(actions(&outcome)[0]["context"])
        .is_equal_to(json!({"a": 2, "b": 3, "c": {"@path": "/name"}}));
}

#[test]
fn dispatch_action_index_outside_a_template_is_an_execution_error() {
    let mut host = host();

    let outcome = fire(&mut host, &event(json!({"a": {"@call": "@index"}})));

    assert_that!(actions(&outcome)).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::ExecutionError);
    assert_that!(outcome.errors[0].surface_id()).is_equal_to(Some("main"));
}

#[test]
fn dispatch_action_extensions_are_attached_as_metadata() {
    let mut host = host();
    let mut extensions = Map::new();
    extensions.insert("attestation".to_owned(), json!("signed"));

    let outcome = host
        .processor
        .dispatch_action(
            "main",
            "btn",
            &event(json!({})),
            ActionScope::default(),
            Gesture::user().with_extensions(extensions),
        )
        .unwrap();

    assert_that!(actions(&outcome)[0]["metadata"])
        .is_equal_to(json!({"extensions": {"attestation": "signed"}}));
}

#[test]
fn dispatch_action_without_extensions_sends_no_metadata() {
    let mut host = host();

    let outcome = fire(&mut host, &event(json!({})));

    assert_that!(actions(&outcome)[0].get("metadata")).is_none();
}

#[test]
fn dispatch_action_extension_key_that_is_not_an_identifier_is_err_and_sends_nothing() {
    let mut host = host();
    let mut extensions = Map::new();
    extensions.insert("com-example-attestation".to_owned(), json!("signed"));

    let error = host
        .processor
        .dispatch_action(
            "main",
            "btn",
            &event(json!({"x": lookup("a")})),
            ActionScope::default(),
            Gesture::user().with_extensions(extensions),
        )
        .unwrap_err();

    assert_that!(error.category()).is_equal_to(Category::Validation);
    assert_that!(host.processor.next_deadline_ms()).is_none();
    assert_that!(host.processor.calls.in_flight()).is_equal_to(0);
}

#[test]
fn dispatch_action_unknown_surface_is_err() {
    let mut host = host();

    let error = host
        .processor
        .dispatch_action(
            "nowhere",
            "btn",
            &event(json!({})),
            ActionScope::default(),
            Gesture::user(),
        )
        .unwrap_err();

    assert_that!(error.category()).is_equal_to(Category::Integrity);
    assert_that!(error.surface_id()).is_equal_to(Some("nowhere"));
}

#[test]
fn dispatch_action_malformed_action_reports_invalid_action_and_sends_nothing() {
    let mut host = host();

    let outcome = fire(&mut host, &json!({"event": {"context": {}}}));

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::InvalidAction);
    assert_that!(outcome.errors[0].surface_id()).is_equal_to(Some("main"));
}

#[test]
fn dispatch_action_function_call_local_writes_data_and_sends_nothing() {
    let mut host = host();

    let outcome = fire(&mut host, &json!({"functionCall": store("/n", json!(9))}));

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).is_empty();
    assert_that!(data(&host, "/n")).is_equal_to(Some(json!(9)));
}

#[test]
fn dispatch_action_function_call_needing_activation_runs_with_a_gesture() {
    let mut host = host();

    let outcome = fire(&mut host, &json!({"functionCall": open()}));

    assert_that!(outcome.errors).is_empty();
    assert_that!(outcome.outbound).is_empty();
}

#[test]
fn dispatch_action_function_call_without_activation_is_an_expression_error_naming_the_function() {
    let mut host = host();

    let outcome = host
        .processor
        .dispatch_action(
            "main",
            "btn",
            &json!({"functionCall": open()}),
            ActionScope::default(),
            Gesture::default(),
        )
        .unwrap();

    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::ExpressionError);
    assert_that!(outcome.errors[0].surface_id()).is_equal_to(Some("main"));
    assert_that!(outcome.errors[0].to_string()).contains("open");
}

#[test]
fn gesture_gives_the_call_a_user_activation() {
    let mut host = host();

    let outcome = host
        .processor
        .gesture(
            "main",
            "btn",
            &json!({"functionCall": open()}),
            ActionScope::default(),
        )
        .unwrap();

    assert_that!(outcome.errors).is_empty();
}

#[test]
fn dispatch_action_function_call_failure_is_an_execution_error_with_the_surface() {
    let mut host = host();

    let outcome = fire(&mut host, &json!({"functionCall": boom()}));

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::ExecutionError);
    assert_that!(outcome.errors[0].surface_id()).is_equal_to(Some("main"));
    assert_that!(outcome.errors[0].to_string()).contains("boom");
}

#[test]
fn dispatch_action_refused_call_is_an_expression_error() {
    let mut host = host();

    let outcome = fire(&mut host, &json!({"functionCall": {"@call": "secret"}}));

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::ExpressionError);
    assert_that!(outcome.errors[0].to_string()).contains("secret");
}

#[test]
fn dispatch_action_routed_function_call_sends_and_ends_on_the_answer() {
    let mut host = host();

    let first = fire(&mut host, &json!({"functionCall": lookup("x")}));
    let second = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(asked(&first)).has_length(1);
    assert_that!(second.outbound).is_empty();
    assert_that!(second.errors).is_empty();
    assert_that!(host.processor.calls.in_flight()).is_equal_to(0);
}

#[test]
fn dispatch_action_event_context_with_unknown_directive_is_expression_error() {
    let mut host = host();

    let outcome = fire(&mut host, &event(json!({"bad": {"@unknown": 1}})));

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::ExpressionError);
    assert_that!(outcome.errors[0].to_string())
        .is_equal_to("Action event context entry 'bad' is invalid".to_owned());
}

#[test]
fn dispatch_action_event_context_with_unknown_directive_after_a_call_fails_when_reached() {
    let mut host = host();
    let waiting = fire(
        &mut host,
        &event(json!({"a": lookup("x"), "b": {"nested": [{"@": 1}]}})),
    );

    let outcome = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(waiting.errors).is_empty();
    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].to_string())
        .is_equal_to("Action event context entry 'b' is invalid".to_owned());
}

#[test]
fn dispatch_action_event_context_escaped_directive_stays_literal() {
    let mut host = host();

    let outcome = fire(&mut host, &event(json!({"ok": {"@@unknown": 1}})));

    assert_that!(outcome.errors).is_empty();
    assert_that!(actions(&outcome)[0]["context"]).is_equal_to(json!({"ok": {"@unknown": 1}}));
}
