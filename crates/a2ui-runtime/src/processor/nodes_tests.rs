use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;
use crate::catalog::test_support::load;
use crate::evaluate::AgentRequest;
use crate::message::{AgentMessage, MessageLimits};
use crate::node::{Node, NodeState, Prop};
use crate::rpc::CallKey;
use crate::{
    CatalogSet, ErrorCode, FixedClock, FunctionRegistry, Pointer, StateLimits, ValidationRules,
};

const V: &str = "1.0";

fn common(name: &str) -> Value {
    json!({"$ref": format!("common_types.json#/$defs/{name}")})
}

/// Catalog `t`: `Text` (a `DynamicString`), `Check` (a `DynamicBoolean`), `Box` (a `Child`),
/// `Column` (a `ChildList`), `Tabs` (a `Child` and a `DynamicString` per tab), `Button` and
/// `Field` (checkable).
fn catalogs() -> CatalogSet {
    let tabs = json!({"type": "array", "items": {"type": "object", "properties": {
        "title": common("DynamicString"), "child": common("Child")}}});
    let catalog = load(
        json!({"catalogId": "t", "protocolVersion": "1.0", "components": {
        "Text": {"type": "object", "properties": {
            "text": common("DynamicString"), "variant": {}}},
        "Check": {"type": "object", "properties": {"value": common("DynamicBoolean")}},
        "Box": {"type": "object", "properties": {"child": common("Child")}},
        "Column": {"type": "object", "properties": {"children": common("ChildList")}},
        "Tabs": {"type": "object", "properties": {"tabs": tabs}},
        "Button": {"type": "object", "properties": {"action": common("Action")}},
        "Common": {"allOf": [{"$ref": "common_types.json#/$defs/ComponentCommon"}],
            "properties": {"text": common("DynamicString")}},
        "Field": {"allOf": [{"$ref": "common_types.json#/$defs/Checkable"}],
            "properties": {"value": common("DynamicString")}},
    }, "functions": {"same": {"type": "object"}, "ask": {"type": "object"},
            "fmt": {"type": "object"}, "store": {"type": "object"},
            "boom": {"type": "object"},
            "open": {"type": "object", "requiresUserActivation": true}}}),
    )
    .unwrap();
    let mut set = CatalogSet::new();
    set.insert(catalog).unwrap();
    set
}

/// `same`, which gives its `value` argument back.
fn functions(catalogs: &CatalogSet) -> FunctionRegistry {
    let mut registry = FunctionRegistry::new();
    let catalog = catalogs.get("t").expect("catalog t");
    registry
        .register(catalog, "fmt", |args, context| {
            let template = args
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default();
            context.interpolate(template).map(Value::String)
        })
        .unwrap();
    registry
        .register(catalog, "store", |args, context| {
            let path = args.get("path").and_then(Value::as_str).unwrap_or_default();
            context.set_data(path, args.get("value").cloned().unwrap_or(Value::Null))?;
            Ok(Value::Null)
        })
        .unwrap();
    registry
        .register(catalog, "boom", |_, _| {
            Err(crate::Error::function("boom", "private detail"))
        })
        .unwrap();
    registry
        .register(catalog, "open", |_, _| Ok(Value::Null))
        .unwrap();
    registry
        .register(catalog, "same", |args, _| {
            Ok(args.get("value").cloned().unwrap_or(Value::Null))
        })
        .unwrap();
    registry
}

fn processor(nodes: bool) -> MessageProcessor {
    let catalogs = catalogs();
    let functions = functions(&catalogs);
    MessageProcessor::new(catalogs, std::sync::Arc::new(FixedClock::default()))
        .with_functions(functions)
        .with_rules(ValidationRules::permissive())
        .with_nodes(nodes)
}

fn message(value: Value) -> AgentMessage {
    AgentMessage::from_json(&value, &MessageLimits::default()).unwrap()
}

/// An `updateComponents` sending `components` to `s`.
fn update(components: Value) -> AgentMessage {
    message(json!({"version": V, "updateComponents": {"surfaceId": "s", "components": components}}))
}

/// An `updateDataModel` writing `value` at `path` of `s`.
fn set(path: &str, value: Value) -> AgentMessage {
    message(json!({"version": V, "updateDataModel":
        {"surfaceId": "s", "path": path, "value": value}}))
}

/// A `createSurface` `s` on catalog `t` holding `components` and `data`.
fn create(components: Value, data: Value) -> AgentMessage {
    message(
        json!({"version": V, "createSurface": {"surfaceId": "s", "catalogId": "t",
        "components": components, "dataModel": data}}),
    )
}

fn built(components: Value, data: Value) -> MessageProcessor {
    let mut processor = processor(true);
    processor.handle(&create(components, data)).unwrap();
    processor
}

fn root_of(processor: &MessageProcessor) -> &Node {
    let root = processor.root("s").expect("a root");
    processor.node("s", root).expect("the root node")
}

fn child<'a>(processor: &'a MessageProcessor, node: &Node, prop: &str) -> &'a Node {
    match node.prop(prop) {
        Some(Prop::Node(id)) => processor.node("s", *id).expect("the child"),
        other => panic!("not a child: {other:?}"),
    }
}

#[test]
fn nodes_off_by_default_has_no_root() {
    let mut processor = processor(false);
    processor
        .handle(&create(
            json!([{"id": "root", "component": "Text", "text": "hi"}]),
            json!({}),
        ))
        .unwrap();
    assert_that!(processor.root("s")).is_none();
}

#[test]
fn create_surface_with_nodes_resolves_the_root() {
    let processor = built(
        json!([{"id": "root", "component": "Text", "text": "hi", "variant": "h1"}]),
        json!({}),
    );
    let root = root_of(&processor);
    assert_that!(root.component_id.as_str()).is_equal_to("root");
    assert_that!(root.instance_id.as_str()).is_equal_to("root");
    assert_that!(root.kind.as_deref()).is_equal_to(Some("Text"));
    assert_that!(root.state).is_equal_to(NodeState::Resolved);
    assert_that!(root.data_path.clone()).is_equal_to(Pointer::root());
    assert_that!(root.prop("text").cloned()).is_equal_to(Some(Prop::Binding {
        value: json!("hi"),
        write: None,
    }));
    assert_that!(root.prop("variant").cloned()).is_equal_to(Some(Prop::Plain(json!("h1"))));
}

#[test]
fn surface_without_root_has_no_root_node() {
    let processor = built(
        json!([{"id": "a", "component": "Text", "text": "hi"}]),
        json!({}),
    );
    assert_that!(processor.root("s")).is_none();
}

#[test]
fn node_ids_are_never_reused_across_surfaces() {
    let mut processor = processor(true);
    processor
        .handle(&create(
            json!([{"id": "root", "component": "Text", "text": "a"}]),
            json!({}),
        ))
        .unwrap();
    let first = processor.root("s").unwrap();
    processor
        .handle(&message(
            json!({"version": V, "deleteSurface": {"surfaceId": "s"}}),
        ))
        .unwrap();
    processor
        .handle(&create(
            json!([{"id": "root", "component": "Text", "text": "a"}]),
            json!({}),
        ))
        .unwrap();
    assert_that!(processor.root("s").unwrap()).is_not_equal_to(first);
}

#[test]
fn delete_surface_drops_the_tree() {
    let mut processor = built(
        json!([{"id": "root", "component": "Text", "text": "a"}]),
        json!({}),
    );
    let root = processor.root("s").unwrap();
    processor
        .handle(&message(
            json!({"version": V, "deleteSurface": {"surfaceId": "s"}}),
        ))
        .unwrap();
    assert_that!(processor.root("s")).is_none();
    assert_that!(processor.node("s", root)).is_none();
}

#[test]
fn node_limit_refuses_the_surface_while_expanding() {
    let mut processor =
        MessageProcessor::new(catalogs(), std::sync::Arc::new(FixedClock::default()))
            .with_nodes(true)
            .with_state_limits(StateLimits::default().with_max_nodes(2));
    let error = processor
        .handle(&create(
            json!([{"id": "root", "component": "Column", "children": ["a", "a", "a"]},
                   {"id": "a", "component": "Text", "text": "A"}]),
            json!({}),
        ))
        .unwrap_err();
    assert_that!(error.to_string()).is_equal_to("Node limit of 2 exceeded".to_owned());
    assert_that!(error.surface_id()).is_equal_to(Some("s"));
    assert_that!(processor.surface("s").is_none()).is_true();
}

#[test]
fn node_limit_counts_diamond_shared_children_per_occurrence() {
    // 1 root + 2 mids + 4 leaves = 7 nodes from 4 components.
    let components = json!([
        {"id": "root", "component": "Column", "children": ["m", "m"]},
        {"id": "m", "component": "Column", "children": ["a", "a"]},
        {"id": "a", "component": "Text", "text": "A"}]);
    let mut roomy = MessageProcessor::new(catalogs(), std::sync::Arc::new(FixedClock::default()))
        .with_nodes(true)
        .with_state_limits(StateLimits::default().with_max_nodes(7));
    roomy
        .handle(&create(components.clone(), json!({})))
        .unwrap();
    let mut tight = MessageProcessor::new(catalogs(), std::sync::Arc::new(FixedClock::default()))
        .with_nodes(true)
        .with_state_limits(StateLimits::default().with_max_nodes(6));
    assert_that!(tight.handle(&create(components, json!({}))).is_err()).is_true();
}

#[test]
fn nodes_off_ignores_the_node_limit() {
    let mut processor =
        MessageProcessor::new(catalogs(), std::sync::Arc::new(FixedClock::default()))
            .with_state_limits(StateLimits::default().with_max_nodes(1));
    processor
        .handle(&create(
            json!([{"id": "root", "component": "Column", "children": ["a", "a"]},
                   {"id": "a", "component": "Text", "text": "A"}]),
            json!({}),
        ))
        .unwrap();
    assert_that!(processor.surface("s").is_some()).is_true();
}

/// A binding the renderer cannot run, so the agent is asked.
fn ask() -> Value {
    json!({"@call": "ask", "args": {}})
}

fn ask_key() -> CallKey {
    CallKey::of(&AgentRequest {
        catalog_id: "t".into(),
        name: "ask".into(),
        args: serde_json::Map::new(),
    })
}

#[test]
fn unknown_type_shared_by_two_occurrences_is_reported_once() {
    let mut processor = processor(true);
    let outcome = processor
        .handle(&create(
            json!([{"id": "root", "component": "Column", "children": ["w", "w"]},
                   {"id": "w", "component": "Widget"}]),
            json!({}),
        ))
        .unwrap();
    assert_that!(outcome.errors.len()).is_equal_to(1);
    let Some(Prop::Nodes(ids)) = root_of(&processor).prop("children").cloned() else {
        panic!("no children");
    };
    assert_that!(ids.len()).is_equal_to(2);
}

#[test]
fn property_the_catalog_does_not_declare_is_not_carried() {
    let processor = built(
        json!([{"id": "root", "component": "Text", "text": "hi", "extra": 1}]),
        json!({}),
    );
    assert_that!(root_of(&processor).prop("extra").is_none()).is_true();
    assert_that!(root_of(&processor).prop("text").is_some()).is_true();
}

#[test]
fn relative_bare_path_resolves_against_the_node_data_path() {
    let processor = built(
        json!([{"id": "root", "component": "Text", "text": {"@path": "name"}}]),
        json!({"name": "Ada"}),
    );
    assert_that!(root_of(&processor).prop("text").cloned()).is_equal_to(Some(Prop::Binding {
        value: json!("Ada"),
        write: Some(Pointer::parse("/name").unwrap()),
    }));
}

#[test]
fn call_to_the_agent_is_pending_sent_and_watched_by_its_node() {
    let mut processor = processor(true);
    let outcome = processor
        .handle(&create(
            json!([{"id": "root", "component": "Text", "text": ask()}]),
            json!({}),
        ))
        .unwrap();
    assert_that!(outcome.outbound.len()).is_equal_to(1);
    let root = root_of(&processor);
    assert_that!(root.prop("text").cloned()).is_equal_to(Some(Prop::Binding {
        value: Value::Null,
        write: None,
    }));
    let tree = processor.trees.get("s").expect("a tree");
    assert_that!(tree.waiting_on(&ask_key())).is_equal_to(vec![root.id]);
}

#[test]
fn pending_boolean_binding_stays_null_until_answered() {
    let processor = built(
        json!([{"id": "root", "component": "Check", "value": ask()}]),
        json!({}),
    );
    assert_that!(root_of(&processor).prop("value").cloned()).is_equal_to(Some(Prop::Binding {
        value: Value::Null,
        write: None,
    }));
}

#[test]
fn refused_message_sends_no_call() {
    let mut processor = processor(true).with_state_limits(StateLimits::default().with_max_nodes(2));
    let error = processor
        .handle(&create(
            json!([{"id": "root", "component": "Column", "children": ["a", "a"]},
                   {"id": "a", "component": "Text", "text": ask()}]),
            json!({}),
        ))
        .unwrap_err();
    assert_that!(error.to_string()).is_equal_to("Node limit of 2 exceeded".to_owned());
    assert_that!(processor.calls.in_flight()).is_equal_to(0);
    // A surface that fits asks again: nothing is left waiting from the refused one.
    let outcome = processor
        .handle(&create(
            json!([{"id": "root", "component": "Column", "children": ["a"]},
                   {"id": "a", "component": "Text", "text": ask()}]),
            json!({}),
        ))
        .unwrap();
    assert_that!(outcome.outbound.len()).is_equal_to(1);
}

fn fmt(template: &str) -> Value {
    json!({"@call": "fmt", "args": {"value": template}})
}

#[test]
fn template_that_does_not_parse_refuses_the_surface() {
    let mut processor = processor(true);
    let error = processor
        .handle(&create(
            json!([{"id": "root", "component": "Text", "text": fmt("Hello ${/unclosed")}]),
            json!({}),
        ))
        .unwrap_err();
    assert_that!(error.category()).is_equal_to(crate::Category::Validation);
    assert_that!(error.to_string()).contains("Unclosed interpolation");
    assert_that!(processor.surface("s").is_none()).is_true();
    assert_that!(processor.take_changes()).is_equal_to(crate::ChangeSet::default());
}

#[test]
fn template_that_does_not_parse_refuses_the_update_and_keeps_the_tree() {
    let mut processor = built(
        json!([{"id": "root", "component": "Text", "text": fmt("Hi ${/name}")}]),
        json!({"name": "Ada"}),
    );
    let before = root_of(&processor).clone();
    let error = processor
        .handle(&message(
            json!({"version": V, "updateComponents": {"surfaceId": "s",
            "components": [{"id": "root", "component": "Text", "text": fmt("Hi ${/name")}]}}),
        ))
        .unwrap_err();
    assert_that!(error.to_string()).contains("Unclosed interpolation");
    assert_that!(root_of(&processor).clone()).is_equal_to(before);
}

#[path = "refresh_tests.rs"]
mod refresh;

#[path = "remove_tests.rs"]
mod remove;

#[path = "template_tests.rs"]
mod template;

#[path = "write_tests.rs"]
mod write;

#[path = "checks_tests.rs"]
mod checks;

#[path = "metadata_tests.rs"]
mod metadata;

#[test]
fn nodes_of_lists_each_node_of_a_component_in_id_order() {
    let processor = built(
        json!([{"id": "root", "component": "Column",
                "children": {"path": "/items", "componentId": "row"}},
               {"id": "row", "component": "Text", "text": "r"}]),
        json!({"items": [1, 2]}),
    );
    let rows = match root_of(&processor).prop("children") {
        Some(Prop::Nodes(rows)) => rows.clone(),
        other => panic!("not a child list: {other:?}"),
    };

    assert_that!(rows).has_length(2);
    assert_that!(processor.nodes_of("s", "row")).is_equal_to(rows);
    assert_that!(processor.nodes_of("s", "root")).is_equal_to(vec![processor.root("s").unwrap()]);
    assert_that!(processor.nodes_of("s", "absent")).is_empty();
    assert_that!(processor.nodes_of("other", "row")).is_empty();
}

#[path = "accessibility_tests.rs"]
mod accessibility;

#[path = "invoke_tests.rs"]
mod invoke;

#[path = "settled_nodes_tests.rs"]
mod settled;

#[path = "review_tests.rs"]
mod review;

#[path = "carried_tests.rs"]
mod carried;

#[path = "props_tests.rs"]
mod props;

#[path = "fresh_tests.rs"]
mod fresh;
