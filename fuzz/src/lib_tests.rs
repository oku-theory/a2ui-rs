use rstest::rstest;
use speculoos::prelude::*;

use super::*;
use a2ui_runtime::{AgentMessage, MessageLimits, MessageProcessor};
use serde_json::json;
use std::collections::BTreeMap;

#[rstest]
#[case::empty(b"", vec![""])]
#[case::one(b"{\"a\": 1}", vec!["{\"a\": 1}"])]
#[case::several(b"{}\0id\0", vec!["{}", "id", ""])]
#[case::leading_nul(b"\0x", vec!["", "x"])]
fn fields_input_splits_at_each_nul(#[case] data: &[u8], #[case] expected: Vec<&str>) {
    assert_that!(fields(data)).is_equal_to(Some(expected));
}

#[test]
fn fields_invalid_utf8_is_none() {
    assert_that!(fields(b"ok\0\xff")).is_none();
}

#[test]
fn outcome_ok_passes_value_through() {
    assert_that!(outcome(Ok::<u8, Error>(7))).is_equal_to(Ok(7));
}

#[test]
fn outcome_error_keeps_code_and_category() {
    let error = outcome(a2ui_runtime::Pointer::parse("/__proto__")).unwrap_err();
    assert_that!((error.0, error.1)).is_equal_to((ErrorCode::DataError, Category::Data));
}

#[test]
fn basic_catalog_loads_once() {
    assert_that!(std::ptr::eq(basic(), basic())).is_true();
}

/// Applies `messages` to `processor`, each one's refusal ignored: a fuzz input holds bad ones.
fn feed(processor: &mut MessageProcessor, messages: &[serde_json::Value]) {
    for message in messages {
        let parsed = AgentMessage::parse(&message.to_string(), &MessageLimits::default()).unwrap();
        let _ = processor.handle(&parsed);
    }
}

fn surface_messages() -> Vec<serde_json::Value> {
    vec![
        json!({"version": "1.0", "createSurface": {"surfaceId": "s", "catalogId": basic().id()}}),
        json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": [
            {"id": "root", "component": "Column", "children": ["a", "ghost"]},
            {"id": "a", "component": "Text", "text": "hi"},
        ]}}),
    ]
}

#[test]
fn node_tree_lists_the_nodes_from_the_root_in_order() {
    let mut processor = node_processor(ValidationRules::permissive());
    feed(&mut processor, &surface_messages());
    let tree = node_tree(&processor, "s").unwrap();
    let ids: Vec<(&str, NodeState)> = tree
        .iter()
        .map(|node| (node.component_id.as_str(), node.state))
        .collect();
    assert_that!(ids).is_equal_to(vec![
        ("root", NodeState::Resolved),
        ("a", NodeState::Resolved),
        ("ghost", NodeState::Pending),
    ]);
}

#[test]
fn node_tree_unknown_surface_is_empty() {
    let processor = node_processor(ValidationRules::permissive());
    assert_that!(node_tree(&processor, "none")).is_equal_to(Ok(vec![]));
}

#[test]
fn node_tree_root_component_without_root_node_is_a_fault() {
    let mut processor = MessageProcessor::new(catalogs(), Arc::new(FixedClock::new(0)))
        .with_rules(ValidationRules::permissive());
    feed(&mut processor, &surface_messages());
    let fault = node_tree(&processor, "s").unwrap_err();
    assert_that!(fault.contains("no root node")).is_true();
}

/// The real tree of `surface_messages`, as a map a test can corrupt, with its root id.
fn real_tree() -> (NodeId, BTreeMap<NodeId, Node>) {
    let mut processor = node_processor(ValidationRules::permissive());
    feed(&mut processor, &surface_messages());
    let nodes = node_tree(&processor, "s").unwrap();
    let root = processor.root("s").unwrap();
    (
        root,
        nodes.into_iter().map(|node| (node.id, node)).collect(),
    )
}

fn id_of(nodes: &BTreeMap<NodeId, Node>, component: &str) -> NodeId {
    nodes
        .values()
        .find(|node| node.component_id == component)
        .unwrap()
        .id
}

/// Walks `nodes` with `held` as the surface's components.
fn walk(root: NodeId, nodes: &BTreeMap<NodeId, Node>, held: &[&str]) -> Result<Vec<Node>, String> {
    check_tree(
        Some(root),
        |id| nodes.get(&id),
        |component| held.contains(&component),
    )
}

#[test]
fn check_tree_real_tree_is_accepted() {
    let (root, nodes) = real_tree();
    assert_that!(walk(root, &nodes, &["root", "a"]).map(|tree| tree.len())).is_equal_to(Ok(3));
}

#[test]
fn check_tree_node_reached_twice_is_a_fault() {
    let (root, mut nodes) = real_tree();
    let a = id_of(&nodes, "a");
    nodes.get_mut(&root).unwrap().props = vec![("children".to_owned(), Prop::Nodes(vec![a, a]))];
    let fault = walk(root, &nodes, &["root", "a"]).unwrap_err();
    assert_that!(fault.contains("reached twice")).is_true();
}

#[test]
fn check_tree_child_not_held_is_a_fault() {
    let (root, mut nodes) = real_tree();
    let a = id_of(&nodes, "a");
    nodes.remove(&a);
    let fault = walk(root, &nodes, &["root", "a"]).unwrap_err();
    assert_that!(fault.contains("listed and not held")).is_true();
}

#[test]
fn check_tree_resolved_node_of_a_missing_component_is_a_fault() {
    let (root, nodes) = real_tree();
    let fault = walk(root, &nodes, &["root"]).unwrap_err();
    assert_that!(fault.contains("`a` is resolved but not held")).is_true();
}

#[test]
fn check_tree_pending_node_of_a_held_component_is_a_fault() {
    let (root, nodes) = real_tree();
    let fault = walk(root, &nodes, &["root", "a", "ghost"]).unwrap_err();
    assert_that!(fault.contains("`ghost` is pending but held")).is_true();
}
