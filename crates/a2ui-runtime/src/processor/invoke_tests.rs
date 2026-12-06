use super::*;
use crate::{Category, NodeId};

fn button(action: Value) -> Value {
    json!({"id": "root", "component": "Button", "action": action})
}

fn go(context: Value) -> Value {
    json!({"event": {"name": "go", "context": context}})
}

fn invoke(processor: &mut MessageProcessor, node: NodeId, options: Option<Value>) -> Outcome {
    processor.invoke("s", node, "action", options).unwrap()
}

fn actions(outcome: &Outcome) -> Vec<Value> {
    crate::processor::host_support::sent(outcome)
        .iter()
        .filter_map(|m| m.get("action").cloned())
        .collect()
}

fn root(processor: &MessageProcessor) -> NodeId {
    processor.root("s").expect("a root")
}

#[test]
fn invoke_fires_the_nodes_action_for_its_component() {
    let mut processor = built(
        json!([button(go(json!({"who": {"@path": "/name"}})))]),
        json!({"name": "Ada"}),
    );
    let id = root(&processor);
    let outcome = invoke(&mut processor, id, None);
    let sent = actions(&outcome);
    assert_that!(sent.len()).is_equal_to(1);
    assert_that!(sent[0]["name"].clone()).is_equal_to(json!("go"));
    assert_that!(sent[0]["sourceComponentId"].clone()).is_equal_to(json!("root"));
    assert_that!(sent[0]["context"].clone()).is_equal_to(json!({"who": "Ada"}));
    assert_that!(sent[0].get("metadata")).is_none();
}

#[test]
fn invoke_reports_the_options_extensions_as_metadata() {
    let mut processor = built(json!([button(go(json!({})))]), json!({}));
    let id = root(&processor);
    let options = json!({"extensions": {"com_example_attestation": "signed"}});
    let outcome = invoke(&mut processor, id, Some(options.clone()));
    assert_that!(actions(&outcome)[0]["metadata"].clone()).is_equal_to(options);
}

#[test]
fn invoke_in_a_template_item_reads_that_items_scope_and_index() {
    let mut processor = built(
        json!([{"id": "root", "component": "Column",
                "children": {"path": "/xs", "componentId": "b"}},
               {"id": "b", "component": "Button", "action": go(json!({
                   "item": {"@path": ""}, "at": {"@call": "@index", "args": {}}}))}]),
        json!({"xs": ["a", "b"]}),
    );
    let kids = match root_of(&processor).prop("children") {
        Some(Prop::Nodes(ids)) => ids.clone(),
        other => panic!("no children: {other:?}"),
    };
    let outcome = invoke(&mut processor, kids[1], None);
    assert_that!(actions(&outcome)[0]["context"].clone())
        .is_equal_to(json!({"item": "b", "at": 1}));
}

#[test]
fn invoke_on_a_property_without_an_action_is_refused() {
    let mut processor = built(
        json!([{"id": "root", "component": "Text", "text": "hi"}]),
        json!({}),
    );
    let id = root(&processor);
    for property in ["text", "missing"] {
        let error = processor.invoke("s", id, property, None).unwrap_err();
        assert_that!(error.to_string()).contains("is not an action");
        assert_that!(error.category()).is_equal_to(Category::Validation);
        assert_that!(error.surface_id()).is_equal_to(Some("s"));
    }
}

#[test]
fn invoke_on_an_unknown_surface_or_node_is_refused() {
    let mut processor = built(json!([button(go(json!({})))]), json!({}));
    let id = root(&processor);
    let surface = processor.invoke("nope", id, "action", None).unwrap_err();
    assert_that!(surface.category()).is_equal_to(Category::Integrity);
    assert_that!(surface.to_string()).contains("Surface not found");
    assert_that!(surface.to_string()).contains("nope");
    assert_that!(surface.surface_id()).is_equal_to(Some("nope"));
    // An id from a processor that has nodes: this one holds none.
    let mut bare = self::processor(false);
    bare.handle(&create(json!([button(go(json!({})))]), json!({})))
        .unwrap();
    let other = bare.invoke("s", id, "action", None).unwrap_err();
    assert_that!(other.to_string()).contains("not found on the surface");
    assert_that!(other.category()).is_equal_to(Category::Integrity);
    assert_that!(other.surface_id()).is_equal_to(Some("s"));
}

#[test]
fn invoke_with_malformed_options_is_refused() {
    let mut processor = built(json!([button(go(json!({})))]), json!({}));
    let id = root(&processor);
    for options in [json!("x"), json!({"extensions": 3})] {
        let error = processor
            .invoke("s", id, "action", Some(options))
            .unwrap_err();
        assert_that!(error.code()).is_equal_to(ErrorCode::InvalidAction);
        assert_that!(error.surface_id()).is_equal_to(Some("s"));
    }
}

#[test]
fn invoke_reports_a_bad_extension_key_as_dispatch_does() {
    let mut processor = built(json!([button(go(json!({})))]), json!({}));
    let id = root(&processor);
    let error = processor
        .invoke(
            "s",
            id,
            "action",
            Some(json!({"extensions": {"bad-key": 1}})),
        )
        .unwrap_err();
    assert_that!(error.category()).is_equal_to(Category::Validation);
    assert_that!(error.surface_id()).is_equal_to(Some("s"));
}

#[test]
fn invoke_without_extensions_sends_no_metadata() {
    let mut processor = built(json!([button(go(json!({})))]), json!({}));
    let id = root(&processor);
    for options in [json!({}), json!({"other": 1}), json!({"extensions": {}})] {
        let outcome = invoke(&mut processor, id, Some(options));
        assert_that!(actions(&outcome)[0].get("metadata")).is_none();
    }
}

#[test]
fn invoke_in_a_nested_template_reads_the_innermost_index() {
    let mut processor = built(
        json!([{"id": "root", "component": "Column",
                "children": {"path": "/rows", "componentId": "row"}},
               {"id": "row", "component": "Column",
                "children": {"path": "cells", "componentId": "b"}},
               {"id": "b", "component": "Button", "action": go(json!({
                   "at": {"@call": "@index", "args": {}}}))}]),
        json!({"rows": [{"cells": ["a", "b"]}, {"cells": ["c", "d"]}]}),
    );
    let rows = match root_of(&processor).prop("children") {
        Some(Prop::Nodes(ids)) => ids.clone(),
        other => panic!("no rows: {other:?}"),
    };
    let cells = match processor
        .node("s", rows[1])
        .and_then(|n| n.prop("children"))
    {
        Some(Prop::Nodes(ids)) => ids.clone(),
        other => panic!("no cells: {other:?}"),
    };
    let outcome = invoke(&mut processor, cells[0], None);
    assert_that!(actions(&outcome)[0]["context"].clone()).is_equal_to(json!({"at": 0}));
}
