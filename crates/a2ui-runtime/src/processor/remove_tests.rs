use super::*;
use crate::{Category, ChangeSet, NodeChange, NodeId};

/// A column listing the texts `a` and `b`.
fn two() -> Value {
    json!([
        {"id": "root", "component": "Column", "children": ["a", "b"]},
        {"id": "a", "component": "Text", "text": "A"},
        {"id": "b", "component": "Text", "text": "B"},
    ])
}

fn children_of(processor: &MessageProcessor) -> Vec<NodeId> {
    match root_of(processor).prop("children") {
        Some(Prop::Nodes(ids)) => ids.clone(),
        other => panic!("no children: {other:?}"),
    }
}

fn strict(components: Value) -> MessageProcessor {
    let mut processor = processor(true).with_rules(ValidationRules::strict());
    processor.handle(&create(components, json!({}))).unwrap();
    processor
}

#[test]
fn remove_component_a_child_leaves_a_placeholder_and_updates_the_parent() {
    let mut processor = built(two(), json!({}));
    let root = processor.root("s").unwrap();
    let [a, b] = children_of(&processor)[..] else {
        panic!("two children");
    };
    let outcome = processor.remove_component("s", "a").unwrap();
    assert_that!(processor.surface("s").unwrap().component("a").is_none()).is_true();
    let [placeholder, kept] = children_of(&processor)[..] else {
        panic!("two children");
    };
    assert_that!(kept).is_equal_to(b);
    assert_that!(processor.node("s", a).is_none()).is_true();
    assert_that!(processor.node("s", placeholder).map(|node| node.state))
        .is_equal_to(Some(NodeState::Pending));
    assert_that!(outcome.changes.nodes).is_equal_to(vec![
        NodeChange::Destroyed {
            surface: "s".to_owned(),
            node: a,
        },
        NodeChange::Created {
            surface: "s".to_owned(),
            node: placeholder,
        },
        NodeChange::Updated {
            surface: "s".to_owned(),
            node: root,
            props: vec!["children".to_owned()],
            metadata: false,
            accessibility: false,
            validation: false,
        },
    ]);
}

#[test]
fn remove_component_the_root_leaves_no_node() {
    let mut processor = built(two(), json!({}));
    let ids: Vec<NodeId> = std::iter::once(processor.root("s").unwrap())
        .chain(children_of(&processor))
        .collect();
    let outcome = processor.remove_component("s", "root").unwrap();
    assert_that!(processor.root("s")).is_none();
    let destroyed: Vec<NodeId> = outcome
        .changes
        .nodes
        .iter()
        .filter_map(|change| match change {
            NodeChange::Destroyed { node, .. } => Some(*node),
            _ => None,
        })
        .collect();
    assert_that!(destroyed).is_equal_to(ids);
}

#[test]
fn remove_component_with_nodes_off_removes_it_from_the_surface() {
    let mut processor = processor(false);
    processor.handle(&create(two(), json!({}))).unwrap();
    let outcome = processor.remove_component("s", "b").unwrap();
    assert_that!(processor.surface("s").unwrap().component("b").is_none()).is_true();
    assert_that!(outcome.changes.nodes.is_empty()).is_true();
}

#[test]
fn remove_component_unknown_id_is_refused_and_changes_nothing() {
    let mut processor = built(two(), json!({}));
    let error = processor.remove_component("s", "nope").unwrap_err();
    assert_that!(error.code()).is_equal_to(ErrorCode::IntegrityError);
    assert_that!(error.category()).is_equal_to(Category::Integrity);
    assert_that!(error.surface_id()).is_equal_to(Some("s"));
    assert_that!(error.to_string())
        .is_equal_to("Component 'nope' not found on the surface".to_owned());
    assert_that!(processor.surface("s").unwrap().component("a").is_some()).is_true();
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn remove_component_unknown_surface_is_refused() {
    let mut processor = built(two(), json!({}));
    let error = processor.remove_component("other", "a").unwrap_err();
    assert_that!(error.code()).is_equal_to(ErrorCode::IntegrityError);
    assert_that!(error.surface_id()).is_equal_to(Some("other"));
    assert_that!(error.to_string()).is_equal_to("Surface not found for message: other".to_owned());
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn remove_component_under_strict_rules_refuses_a_root_removal_that_leaves_others() {
    let mut processor = strict(json!([
        {"id": "root", "component": "Column", "children": ["a"]},
        {"id": "a", "component": "Text", "text": "A"},
    ]));
    let before = children_of(&processor);
    let error = processor.remove_component("s", "root").unwrap_err();
    assert_that!(error.surface_id()).is_equal_to(Some("s"));
    assert_that!(error.code()).is_equal_to(ErrorCode::ValidationFailed);
    assert_that!(processor.surface("s").unwrap().component("root").is_some()).is_true();
    assert_that!(children_of(&processor)).is_equal_to(before);
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn remove_component_under_strict_rules_refuses_a_dangling_edge_and_changes_nothing() {
    let mut processor = strict(json!([
        {"id": "root", "component": "Column", "children": ["a"]},
        {"id": "a", "component": "Text", "text": "A"},
    ]));
    let before = children_of(&processor);
    let error = processor.remove_component("s", "a").unwrap_err();
    assert_that!(error.to_string().contains("non-existent component 'a'")).is_true();
    assert_that!(processor.surface("s").unwrap().component("a").is_some()).is_true();
    assert_that!(children_of(&processor)).is_equal_to(before);
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn remove_component_under_strict_rules_removes_a_lone_root() {
    let mut processor = strict(json!([{"id": "root", "component": "Text", "text": "A"}]));
    processor.remove_component("s", "root").unwrap();
    assert_that!(processor.surface("s").unwrap().component("root").is_none()).is_true();
    assert_that!(processor.root("s")).is_none();
}
