use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;

#[test]
fn read_a_body_the_schema_never_saw_names_the_missing_field() {
    let error = read(Action::DeleteSurface, &json!({})).err();
    assert_that!(error.map(|e| e.to_string())).is_equal_to(Some(
        "Validated message lacks a usable 'surfaceId'".to_owned(),
    ));
}

#[test]
fn read_a_body_that_is_not_an_object_names_the_action() {
    let error = read(Action::CreateSurface, &json!(1)).err();
    assert_that!(error.map(|e| e.to_string())).is_equal_to(Some(
        "Validated message lacks a usable 'createSurface'".to_owned(),
    ));
}

#[test]
fn read_update_components_without_components_names_the_missing_field() {
    let body = json!({"surfaceId": "s1"});
    let error = read(Action::UpdateComponents, &body).err();
    assert_that!(error.map(|e| e.to_string())).is_equal_to(Some(
        "Validated message lacks a usable 'components'".to_owned(),
    ));
}

#[test]
fn read_create_surface_without_components_has_none() {
    let body = json!({"surfaceId": "s1"});
    let message = read(Action::CreateSurface, &body).ok();
    assert_that!(
        message.map(|m| matches!(m, AgentMessage::CreateSurface(c) if c.components.is_empty()))
    )
    .is_equal_to(Some(true));
}

#[rstest]
#[case::both(json!({"functionCallId": "c", "value": 1, "error": {"code": "E", "message": "m"}}))]
#[case::neither(json!({"functionCallId": "c"}))]
#[case::error_without_message(json!({"functionCallId": "c", "error": {"code": "E"}}))]
fn read_a_response_the_schema_never_saw_names_the_missing_field(#[case] body: Value) {
    let error = read(Action::AgentFunctionResponse, &body).err();

    assert_that!(error.map(|e| e.to_string()).as_deref())
        .is_some()
        .starts_with("Validated message lacks a usable '");
}

#[test]
fn read_a_call_without_a_catalog_id_names_the_missing_field() {
    let body = json!({"functionCallId": "c", "callFunction": {"@call": "f"}});

    let error = read(Action::CallRendererFunction, &body).err();

    assert_that!(error.map(|e| e.to_string())).is_equal_to(Some(
        "Validated message lacks a usable 'catalogId'".to_owned(),
    ));
}
