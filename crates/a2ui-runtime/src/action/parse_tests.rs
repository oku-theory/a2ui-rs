use serde_json::json;
use speculoos::prelude::*;

use super::Action;
use crate::ErrorCode;

fn context(action: &Action) -> Vec<(String, serde_json::Value)> {
    match action {
        Action::Event { context, .. } => context.clone(),
        Action::Function(_) => panic!("an event was expected"),
    }
}

#[test]
fn parse_event_with_name_only_has_no_message_and_no_context() {
    let action = Action::parse(&json!({"event": {"name": "go"}})).unwrap();

    assert_that!(action).is_equal_to(Action::Event {
        name: "go".to_owned(),
        user_message: None,
        context: Vec::new(),
    });
}

#[test]
fn parse_event_context_lists_entries_in_document_order() {
    let action = Action::parse(&json!({"event": {"name": "go", "context": {
        "stock": 1, "rate": 2, "alpha": 3
    }}}))
    .unwrap();

    let keys: Vec<String> = context(&action).into_iter().map(|(key, _)| key).collect();
    assert_that!(keys).is_equal_to(vec![
        "stock".to_owned(),
        "rate".to_owned(),
        "alpha".to_owned(),
    ]);
}

#[test]
fn parse_context_keys_path_and_call_are_literal_keys() {
    let action = Action::parse(&json!({"event": {"name": "go", "context": {
        "@path": "/a", "@call": "b"
    }}}))
    .unwrap();

    assert_that!(context(&action)).is_equal_to(vec![
        ("@path".to_owned(), json!("/a")),
        ("@call".to_owned(), json!("b")),
    ]);
}

#[test]
fn parse_missing_name_is_an_invalid_action() {
    let error = Action::parse(&json!({"event": {"context": {}}})).unwrap_err();

    assert_that!(error.code()).is_equal_to(ErrorCode::InvalidAction);
}

#[test]
fn parse_non_string_name_is_an_invalid_action() {
    let error = Action::parse(&json!({"event": {"name": 7}})).unwrap_err();

    assert_that!(error.code()).is_equal_to(ErrorCode::InvalidAction);
}

#[rstest::rstest]
#[case::number(json!(12345))]
#[case::boolean(json!(true))]
#[case::array(json!(["a"]))]
fn parse_non_string_user_message_is_an_invalid_action(#[case] message: serde_json::Value) {
    let error =
        Action::parse(&json!({"event": {"name": "go", "userMessage": message}})).unwrap_err();

    assert_that!(error.code()).is_equal_to(ErrorCode::InvalidAction);
}

#[test]
fn parse_null_user_message_is_absent() {
    let action = Action::parse(&json!({"event": {"name": "go", "userMessage": null}})).unwrap();

    assert_that!(action).is_equal_to(Action::Event {
        name: "go".to_owned(),
        user_message: None,
        context: Vec::new(),
    });
}

#[test]
fn parse_user_message_binding_is_kept_for_evaluation() {
    let binding = json!({"@path": "/greeting"});

    let action =
        Action::parse(&json!({"event": {"name": "go", "userMessage": binding.clone()}})).unwrap();

    assert_that!(action).is_equal_to(Action::Event {
        name: "go".to_owned(),
        user_message: Some(binding),
        context: Vec::new(),
    });
}

#[test]
fn parse_function_call_form_keeps_the_call() {
    let call = json!({"@call": "store", "args": {"path": "/n"}});

    let action = Action::parse(&json!({"functionCall": call.clone()})).unwrap();

    assert_that!(action).is_equal_to(Action::Function(call.as_object().unwrap().clone()));
}

#[rstest::rstest]
#[case::empty(json!({}))]
#[case::not_an_object(json!("go"))]
#[case::both_forms(json!({"event": {"name": "a"}, "functionCall": {"@call": "x"}}))]
#[case::unknown_form(json!({"nope": {}}))]
#[case::event_extra_key(json!({"event": {"name": "a", "extra": 1}}))]
#[case::context_not_an_object(json!({"event": {"name": "a", "context": [1]}}))]
#[case::function_call_not_an_object(json!({"functionCall": "x"}))]
fn parse_malformed_action_is_an_invalid_action(#[case] value: serde_json::Value) {
    let error = Action::parse(&value).unwrap_err();

    assert_that!(error.code()).is_equal_to(ErrorCode::InvalidAction);
}
