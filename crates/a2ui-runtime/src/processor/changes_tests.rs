use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;
use crate::catalog::test_support::load;
use crate::message::{AgentMessage, MessageLimits};
use crate::{CatalogSet, FixedClock, NodeId, Pointer, Prop, ValidationRules};

fn catalogs() -> CatalogSet {
    let children = json!({"$ref": "common_types.json#/$defs/ChildList"});
    let text = json!({"$ref": "common_types.json#/$defs/DynamicString"});
    let catalog = load(
        json!({"catalogId": "t", "protocolVersion": "1.0", "components": {
            "Text": {"type": "object", "properties": {"text": text}},
            "Column": {"type": "object", "properties": {"children": children}},
        }}),
    )
    .unwrap();
    let mut set = CatalogSet::new();
    set.insert(catalog).unwrap();
    set
}

fn processor(nodes: bool) -> MessageProcessor {
    MessageProcessor::new(catalogs(), std::sync::Arc::new(FixedClock::default()))
        .with_rules(ValidationRules::permissive())
        .with_nodes(nodes)
}

fn message(value: Value) -> AgentMessage {
    AgentMessage::from_json(&value, &MessageLimits::default()).unwrap()
}

/// A `createSurface` `s`: a column listing a text twice, and a lone text.
fn create() -> Value {
    json!({"version": "1.0", "createSurface": {"surfaceId": "s", "catalogId": "t",
        "components": [
            {"id": "root", "component": "Column", "children": ["a", "a", "b"]},
            {"id": "a", "component": "Text", "text": "A"},
            {"id": "b", "component": "Text", "text": "B"}]}})
}

fn write(path: &str, value: Value) -> Value {
    json!({"version": "1.0", "updateDataModel": {"surfaceId": "s", "path": path, "value": value}})
}

fn delete() -> Value {
    json!({"version": "1.0", "deleteSurface": {"surfaceId": "s"}})
}

/// The ids of the root and its children, in tree order.
fn tree_ids(processor: &MessageProcessor) -> Vec<NodeId> {
    let root = processor.root("s").expect("a root");
    let Some(Prop::Nodes(children)) = processor.node("s", root).and_then(|n| n.prop("children"))
    else {
        panic!("no children");
    };
    std::iter::once(root)
        .chain(children.iter().copied())
        .collect()
}

/// The ids of the nodes a change set made, in order.
fn tree_ids_of(changes: &ChangeSet) -> Vec<NodeId> {
    changes
        .nodes
        .iter()
        .filter_map(|change| match change {
            NodeChange::Created { node, .. } => Some(*node),
            _ => None,
        })
        .collect()
}

fn created(ids: &[NodeId]) -> Vec<NodeChange> {
    ids.iter()
        .map(|node| NodeChange::Created {
            surface: "s".to_owned(),
            node: *node,
        })
        .collect()
}

fn destroyed(ids: &[NodeId]) -> Vec<NodeChange> {
    ids.iter()
        .map(|node| NodeChange::Destroyed {
            surface: "s".to_owned(),
            node: *node,
        })
        .collect()
}

#[test]
fn change_set_merge_appends_each_list_in_order() {
    let mut first = ChangeSet {
        paths: vec![("s".to_owned(), Pointer::parse("/a").unwrap())],
        created_surfaces: vec!["one".to_owned()],
        ..ChangeSet::default()
    };
    let second = ChangeSet {
        paths: vec![("s".to_owned(), Pointer::parse("/b").unwrap())],
        created_surfaces: vec!["two".to_owned()],
        deleted_surfaces: vec!["old".to_owned()],
        ..ChangeSet::default()
    };

    first.merge(second);

    assert_that!(first.created_surfaces).is_equal_to(vec!["one".to_owned(), "two".to_owned()]);
    assert_that!(first.deleted_surfaces).is_equal_to(vec!["old".to_owned()]);
    assert_that!(first.paths.len()).is_equal_to(2);
}

#[test]
fn change_set_merge_appends_the_nodes() {
    let mut processor = processor(true);
    processor.handle(&message(create())).unwrap();
    let ids = tree_ids(&processor);
    let mut first = ChangeSet::default();
    first.nodes.extend(created(&ids[..1]));
    let mut second = ChangeSet::default();
    second.nodes.extend(destroyed(&ids[1..2]));

    first.merge(second);

    let mut expected = created(&ids[..1]);
    expected.extend(destroyed(&ids[1..2]));
    assert_that!(first.nodes).is_equal_to(expected);
}

#[test]
fn create_surface_without_nodes_reports_the_surface_only() {
    let mut processor = processor(false);

    let outcome = processor.handle(&message(create())).unwrap();

    assert_that!(outcome.changes.created_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(outcome.changes.nodes).is_empty();
}

#[test]
fn create_surface_with_nodes_reports_each_node_created_once_in_tree_order() {
    let mut processor = processor(true);

    let outcome = processor.handle(&message(create())).unwrap();

    let ids = tree_ids(&processor);
    assert_that!(ids.len()).is_equal_to(4);
    assert_that!(outcome.changes.nodes).is_equal_to(created(&ids));
}

#[test]
fn handle_drains_the_queue_into_the_outcome() {
    let mut processor = processor(true);
    let outcome = processor.handle(&message(create())).unwrap();

    assert_that!(outcome.changes.created_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(outcome.changes.nodes.len()).is_equal_to(4);
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn activation_and_explicit_rules_entry_points_drain_the_queue() {
    let mut processor = processor(true);
    let outcome = processor
        .handle_with_activation(&message(create()), true)
        .unwrap();
    assert_that!(outcome.changes.created_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());

    let outcome = processor
        .handle_with(
            &message(write("/a", json!(1))),
            ValidationRules::permissive(),
        )
        .unwrap();
    assert_that!(outcome.changes.paths.len()).is_equal_to(1);
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());

    let batch = json!([write("/b", json!(2))]);
    let outcome = processor
        .handle_batch_with(&batch, ValidationRules::permissive())
        .unwrap();
    assert_that!(outcome.changes.paths.len()).is_equal_to(1);
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn delete_without_nodes_reports_the_surface_and_no_node() {
    let mut processor = processor(false);
    processor.handle(&message(create())).unwrap();

    let outcome = processor.handle(&message(delete())).unwrap();

    assert_that!(outcome.changes.deleted_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(outcome.changes.nodes).is_empty();
}

#[test]
fn delete_after_dispose_destroys_no_node_twice() {
    let mut processor = processor(true);
    processor.handle(&message(create())).unwrap();
    let ids = tree_ids(&processor);
    let disposed = processor.dispose_surface("s");
    assert_that!(disposed.changes.nodes).is_equal_to(destroyed(&ids));

    let outcome = processor.handle(&message(delete())).unwrap();

    assert_that!(outcome.changes.nodes).is_empty();
    assert_that!(outcome.changes.deleted_surfaces).is_equal_to(vec!["s".to_owned()]);
}

#[test]
fn dispose_surface_delivers_what_a_failed_batch_left_queued() {
    let mut processor = processor(true);
    let _ = processor.handle_batch(&json!([create(), create()]));

    let outcome = processor.dispose_surface("s");

    assert_that!(outcome.changes.created_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(outcome.changes.nodes.len()).is_equal_to(8);
}

#[test]
fn update_data_model_reports_the_path_written() {
    let mut processor = processor(false);
    processor.handle(&message(create())).unwrap();

    let outcome = processor
        .handle(&message(write("/user/name", json!("Ada"))))
        .unwrap();

    assert_that!(outcome.changes.paths).is_equal_to(vec![(
        "s".to_owned(),
        Pointer::parse("/user/name").unwrap(),
    )]);
}

#[test]
fn refused_message_queues_no_change() {
    let mut processor = processor(true);
    processor.handle(&message(create())).unwrap();

    let refused = processor.handle(&message(write("/", json!(5))));

    assert_that!(refused.is_err()).is_true();
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn delete_surface_destroys_each_node_once() {
    let mut processor = processor(true);
    processor.handle(&message(create())).unwrap();
    let ids = tree_ids(&processor);

    let outcome = processor.handle(&message(delete())).unwrap();

    assert_that!(outcome.changes.nodes).is_equal_to(destroyed(&ids));
    assert_that!(outcome.changes.deleted_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(processor.root("s")).is_none();
}

#[test]
fn delete_of_an_unknown_surface_reports_nothing() {
    let mut processor = processor(true);

    let outcome = processor.handle(&message(delete())).unwrap();

    assert_that!(outcome.changes).is_equal_to(ChangeSet::default());
}

#[test]
fn dispose_surface_destroys_the_tree_and_keeps_the_surface() {
    let mut processor = processor(true);
    processor.handle(&message(create())).unwrap();
    let ids = tree_ids(&processor);

    let outcome = processor.dispose_surface("s");

    assert_that!(outcome.changes.nodes).is_equal_to(destroyed(&ids));
    assert_that!(outcome.changes.deleted_surfaces).is_empty();
    assert_that!(processor.root("s")).is_none();
    assert_that!(processor.surface("s").is_some()).is_true();
}

#[test]
fn dispose_surface_twice_destroys_nothing_the_second_time() {
    let mut processor = processor(true);
    processor.handle(&message(create())).unwrap();
    processor.dispose_surface("s");

    let outcome = processor.dispose_surface("s");

    assert_that!(outcome.changes).is_equal_to(ChangeSet::default());
}

#[test]
fn failed_batch_keeps_the_changes_of_its_applied_messages_queued() {
    let mut processor = processor(true);
    let batch = json!([create(), write("/a", json!(1)), {"version": "1.0"}]);

    let error = processor.handle_batch(&batch);

    assert_that!(error.is_err()).is_true();
    let queued = processor.take_changes();
    assert_that!(queued.created_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(queued.paths.len()).is_equal_to(1);
    assert_that!(queued.nodes.len()).is_equal_to(4);
}

#[test]
fn batch_failing_while_applying_keeps_the_earlier_changes_queued() {
    let mut processor = processor(true);
    let batch = json!([create(), write("/a", json!(1)), create()]);

    let error = processor.handle_batch(&batch).unwrap_err();

    assert_that!(error.message_index()).is_equal_to(Some(2));
    let queued = processor.take_changes();
    assert_that!(queued.created_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(queued.paths).is_equal_to(vec![("s".to_owned(), Pointer::parse("/a").unwrap())]);
    assert_that!(queued.nodes.len()).is_equal_to(4);
}

#[test]
fn batch_that_succeeds_appends_every_message_in_order() {
    let mut processor = processor(true);
    let batch = json!([
        create(),
        write("/a", json!(1)),
        write("/b", json!(2)),
        delete()
    ]);

    let outcome = processor.handle_batch(&batch).unwrap();

    let ids = tree_ids_of(&outcome.changes);
    let mut expected = created(&ids);
    expected.extend(destroyed(&ids));
    assert_that!(outcome.changes.nodes.clone()).is_equal_to(expected);
    let changes = outcome.changes;
    assert_that!(changes.created_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(changes.deleted_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(changes.paths).is_equal_to(vec![
        ("s".to_owned(), Pointer::parse("/a").unwrap()),
        ("s".to_owned(), Pointer::parse("/b").unwrap()),
    ]);
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn next_ok_call_delivers_what_a_failed_batch_left_queued() {
    let mut processor = processor(false);
    let _ = processor.handle_batch(&json!([create(), {"version": "1.0"}]));

    let outcome = processor.handle(&message(write("/a", json!(1)))).unwrap();

    assert_that!(outcome.changes.created_surfaces).is_equal_to(vec!["s".to_owned()]);
    assert_that!(outcome.changes.paths.len()).is_equal_to(1);
}
