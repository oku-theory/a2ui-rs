use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;

fn object(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

#[test]
fn fixture_names_the_v1_catalog_and_rewrites_component_bindings() {
    let mut doc = object(json!({
        "catalog": "../specification/v0_9_1/catalogs/basic/catalog.json",
        "data": {"people": [{"path": "kept"}]},
        "components": [{"id": "f", "component": "TextField", "value": {"path": "name"}}],
    }));
    fixture(&mut doc);
    assert_that!(doc["catalog"]).is_equal_to(json!("../catalogs/basic/v1/catalog.json"));
    assert_that!(doc["components"][0]["value"]).is_equal_to(json!({"@path": "name"}));
    assert_that!(doc["data"]).is_equal_to(json!({"people": [{"path": "kept"}]}));
}

#[test]
fn template_children_keep_their_two_keys() {
    let mut doc = object(json!({
        "components": [{"id": "r", "children": {"componentId": "c", "path": "/people"}}],
    }));
    fixture(&mut doc);
    assert_that!(doc["components"][0]["children"])
        .is_equal_to(json!({"componentId": "c", "path": "/people"}));
}

#[test]
fn step_upgrades_component_bindings() {
    let mut update = object(json!({
        "op": "update_components",
        "components": [{"id": "l", "component": "Text", "text": {"path": "/greeting"}}],
    }));
    step(&mut update).unwrap();
    assert_that!(update["components"][0]["text"]).is_equal_to(json!({"@path": "/greeting"}));
}

#[test]
fn step_upgrades_message_versions_and_components_but_not_data() {
    let mut process = object(json!({
        "op": "process_messages",
        "messages": [
            {"version": "v0.9", "updateComponents": {"surfaceId": "s", "components": [
                {"id": "a", "component": "Text", "text": {"path": "/t"}}]}},
            {"version": "v0.9", "updateDataModel": {"surfaceId": "s", "path": "/x",
                "value": {"path": "kept"}}},
            {"version": "v0.9", "deleteSurface": {"surfaceId": "s"}},
        ],
    }));
    step(&mut process).unwrap();
    let messages = &process["messages"];
    assert_that!(messages[0]["version"]).is_equal_to(json!("1.0"));
    assert_that!(messages[0]["updateComponents"]["components"][0]["text"])
        .is_equal_to(json!({"@path": "/t"}));
    assert_that!(messages[1]["updateDataModel"]["value"]).is_equal_to(json!({"path": "kept"}));
    assert_that!(messages[2]["version"]).is_equal_to(json!("1.0"));
}

#[test]
fn step_refuses_a_create_surface_message() {
    let mut process = object(json!({
        "op": "process_messages",
        "messages": [{"version": "v0.9", "createSurface": {"surfaceId": "s", "catalogId": "c"}}],
    }));
    let err = step(&mut process).unwrap_err();
    assert_that!(err).contains("createSurface");
}

#[test]
fn fixture_and_step_components_rename_a_function_call_to_the_v1_key() {
    let mut doc = object(json!({"components": [{"id": "b", "action": {"functionCall":
        {"call": "openUrl", "args": {"url": "u"}}}}]}));
    fixture(&mut doc);
    assert_that!(doc["components"][0]["action"])
        .is_equal_to(json!({"functionCall": {"@call": "openUrl", "args": {"url": "u"}}}));
    let mut update = object(json!({"op": "update_components", "components": [
        {"id": "b", "action": {"functionCall": {"call": "openUrl", "args": {}}}}]}));
    step(&mut update).unwrap();
    assert_that!(update["components"][0]["action"]["functionCall"])
        .is_equal_to(json!({"@call": "openUrl", "args": {}}));
}

#[test]
fn a_call_key_elsewhere_is_left_alone() {
    let mut doc = object(json!({"components": [{"id": "b", "text": {"call": "x"}}]}));
    fixture(&mut doc);
    assert_that!(doc["components"][0]["text"]).is_equal_to(json!({"call": "x"}));
}
