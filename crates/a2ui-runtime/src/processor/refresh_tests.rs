use super::*;
use crate::{ErrorCode, NodeChange, NodeId};

/// An `updateComponents` for surface `s`.
fn update(components: Value) -> AgentMessage {
    message(json!({"version": V, "updateComponents": {"surfaceId": "s", "components": components}}))
}

/// An `updateDataModel` for surface `s`.
fn write(path: &str, value: Value) -> AgentMessage {
    message(
        json!({"version": V, "updateDataModel": {"surfaceId": "s", "path": path, "value": value}}),
    )
}

fn nodes_of(outcome: &Outcome) -> &[NodeChange] {
    &outcome.changes.nodes
}

fn children_of(processor: &MessageProcessor) -> Vec<NodeId> {
    match root_of(processor).prop("children") {
        Some(Prop::Nodes(ids)) => ids.clone(),
        other => panic!("no children: {other:?}"),
    }
}

fn updated(node: NodeId, props: &[&str]) -> NodeChange {
    NodeChange::Updated {
        surface: "s".to_owned(),
        node,
        props: props.iter().map(|prop| (*prop).to_owned()).collect(),
        metadata: false,
        accessibility: false,
        validation: false,
    }
}

fn text(id: &str, text: Value) -> Value {
    json!({"id": id, "component": "Text", "text": text})
}

fn column(children: &[&str]) -> Value {
    json!({"id": "root", "component": "Column", "children": children})
}

#[test]
fn update_components_same_type_refreshes_the_node_in_place() {
    let mut processor = built(json!([text("root", json!("a"))]), json!({}));
    let root = processor.root("s").unwrap();
    let outcome = processor
        .handle(&update(json!([text("root", json!("b"))])))
        .unwrap();
    assert_that!(processor.root("s")).is_equal_to(Some(root));
    assert_that!(nodes_of(&outcome)).is_equal_to(&[updated(root, &["text"])][..]);
    assert_that!(root_of(&processor).prop("text").cloned()).is_equal_to(Some(Prop::Binding {
        value: json!("b"),
        write: None,
    }));
}

#[test]
fn update_components_identical_definition_changes_nothing() {
    let mut processor = built(json!([text("root", json!("a"))]), json!({}));
    let outcome = processor
        .handle(&update(json!([text("root", json!("a"))])))
        .unwrap();
    assert_that!(nodes_of(&outcome).is_empty()).is_true();
}

#[test]
fn update_components_leaves_unrelated_siblings_and_their_ids() {
    let mut processor = built(
        json!([
            column(&["a", "b"]),
            text("a", json!("A")),
            text("b", json!("B"))
        ]),
        json!({}),
    );
    let before = children_of(&processor);
    let outcome = processor
        .handle(&update(json!([text("a", json!("A2"))])))
        .unwrap();
    assert_that!(children_of(&processor)).is_equal_to(before.clone());
    assert_that!(nodes_of(&outcome)).is_equal_to(&[updated(before[0], &["text"])][..]);
}

#[test]
fn update_components_type_change_replaces_the_node_and_updates_its_parent() {
    let mut processor = built(json!([column(&["a"]), text("a", json!("A"))]), json!({}));
    let root = processor.root("s").unwrap();
    let old = children_of(&processor)[0];
    let outcome = processor
        .handle(&update(json!([
            {"id": "a", "component": "Check", "value": true}
        ])))
        .unwrap();
    let new = children_of(&processor)[0];
    assert_that!(new).is_not_equal_to(old);
    assert_that!(processor.node("s", old).is_none()).is_true();
    assert_that!(nodes_of(&outcome)).is_equal_to(
        &[
            NodeChange::Destroyed {
                surface: "s".to_owned(),
                node: old,
            },
            NodeChange::Created {
                surface: "s".to_owned(),
                node: new,
            },
            updated(root, &["children"]),
        ][..],
    );
}

#[test]
fn update_components_arrival_of_a_pending_child_replaces_its_placeholder() {
    let mut processor = built(json!([column(&["a"])]), json!({}));
    let root = processor.root("s").unwrap();
    let placeholder = children_of(&processor)[0];
    assert_that!(processor.node("s", placeholder).map(|node| node.state))
        .is_equal_to(Some(NodeState::Pending));
    let outcome = processor
        .handle(&update(json!([text("a", json!("A"))])))
        .unwrap();
    let new = children_of(&processor)[0];
    assert_that!(processor.node("s", new).map(|node| node.state))
        .is_equal_to(Some(NodeState::Resolved));
    assert_that!(nodes_of(&outcome)).is_equal_to(
        &[
            NodeChange::Destroyed {
                surface: "s".to_owned(),
                node: placeholder,
            },
            NodeChange::Created {
                surface: "s".to_owned(),
                node: new,
            },
            updated(root, &["children"]),
        ][..],
    );
}

#[test]
fn update_components_still_absent_child_keeps_its_placeholder() {
    let mut processor = built(json!([column(&["a"])]), json!({}));
    let placeholder = children_of(&processor)[0];
    let outcome = processor.handle(&update(json!([column(&["a"])]))).unwrap();
    assert_that!(children_of(&processor)).is_equal_to(vec![placeholder]);
    assert_that!(nodes_of(&outcome).is_empty()).is_true();
}

#[test]
fn update_components_matches_children_by_occurrence() {
    let mut processor = built(
        json!([column(&["a", "a", "a"]), text("a", json!("A"))]),
        json!({}),
    );
    let before = children_of(&processor);
    let grown = processor
        .handle(&update(json!([column(&["a", "a", "a", "a"])])))
        .unwrap();
    let after = children_of(&processor);
    assert_that!(after[..3].to_vec()).is_equal_to(before.clone());
    assert_that!(grown.changes.nodes.len()).is_equal_to(2);
    processor.handle(&update(json!([column(&["a"])]))).unwrap();
    assert_that!(children_of(&processor)).is_equal_to(vec![before[0]]);
}

#[test]
fn update_components_root_type_change_replaces_the_root() {
    let mut processor = built(json!([text("root", json!("a"))]), json!({}));
    let old = processor.root("s").unwrap();
    let outcome = processor
        .handle(&update(json!([
            {"id": "root", "component": "Check", "value": true}
        ])))
        .unwrap();
    let new = processor.root("s").unwrap();
    assert_that!(new).is_not_equal_to(old);
    assert_that!(nodes_of(&outcome)).is_equal_to(
        &[
            NodeChange::Destroyed {
                surface: "s".to_owned(),
                node: old,
            },
            NodeChange::Created {
                surface: "s".to_owned(),
                node: new,
            },
        ][..],
    );
}

#[test]
fn update_components_adding_the_root_creates_its_node() {
    let mut processor = built(json!([text("a", json!("A"))]), json!({}));
    assert_that!(processor.root("s")).is_none();
    let outcome = processor
        .handle(&update(json!([text("root", json!("r"))])))
        .unwrap();
    let root = processor.root("s").unwrap();
    assert_that!(nodes_of(&outcome)).is_equal_to(
        &[NodeChange::Created {
            surface: "s".to_owned(),
            node: root,
        }][..],
    );
}

#[test]
fn batch_create_then_update_reports_created_then_updated() {
    let mut processor = processor(true);
    let outcome = processor
        .handle_batch(&json!([
            {"version": V, "createSurface": {"surfaceId": "s", "catalogId": "t",
                "components": [text("root", json!("a"))]}},
            {"version": V, "updateComponents": {"surfaceId": "s",
                "components": [text("root", json!("b"))]}},
        ]))
        .unwrap();
    let root = processor.root("s").unwrap();
    assert_that!(nodes_of(&outcome)).is_equal_to(
        &[
            NodeChange::Created {
                surface: "s".to_owned(),
                node: root,
            },
            updated(root, &["text"]),
        ][..],
    );
}

#[test]
fn update_components_keeps_parent_and_component_indexes_current() {
    let mut processor = built(json!([column(&["a"]), text("a", json!("A"))]), json!({}));
    let old = children_of(&processor)[0];
    processor
        .handle(&update(json!([
            {"id": "a", "component": "Check", "value": true}
        ])))
        .unwrap();
    let new = children_of(&processor)[0];
    let root = processor.root("s").unwrap();
    let tree = processor.trees.get("s").unwrap();
    assert_that!(tree.parent(new)).is_equal_to(Some(root));
    assert_that!(tree.parent(old)).is_none();
    assert_that!(tree.of_component("a").collect::<Vec<_>>()).is_equal_to(vec![new]);
}

#[test]
fn update_data_model_refreshes_the_nodes_reading_the_path_only() {
    let mut processor = built(
        json!([
            column(&["a", "b"]),
            text("a", json!({"@path": "/x"})),
            text("b", json!({"@path": "/y"}))
        ]),
        json!({"x": "1", "y": "2"}),
    );
    let before = children_of(&processor);
    let outcome = processor.handle(&write("/x", json!("3"))).unwrap();
    assert_that!(nodes_of(&outcome)).is_equal_to(&[updated(before[0], &["text"])][..]);
    assert_that!(
        processor
            .node("s", before[0])
            .and_then(|node| node.prop("text").cloned())
    )
    .is_equal_to(Some(Prop::Binding {
        value: json!("3"),
        write: Some(Pointer::parse("/x").unwrap()),
    }));
}

#[test]
fn update_data_model_of_an_unread_path_changes_no_node() {
    let mut processor = built(
        json!([text("root", json!({"@path": "/x"}))]),
        json!({"x": "1"}),
    );
    let outcome = processor.handle(&write("/other", json!(1))).unwrap();
    assert_that!(nodes_of(&outcome).is_empty()).is_true();
}

#[test]
fn update_data_model_to_the_same_value_changes_no_node() {
    let mut processor = built(
        json!([text("root", json!({"@path": "/x"}))]),
        json!({"x": "1"}),
    );
    let outcome = processor.handle(&write("/x", json!("1"))).unwrap();
    assert_that!(nodes_of(&outcome).is_empty()).is_true();
}

#[test]
fn update_data_model_deleting_a_read_path_updates_the_reader() {
    let mut processor = built(
        json!([text("root", json!({"@path": "/x"}))]),
        json!({"x": "1"}),
    );
    let root = processor.root("s").unwrap();
    let outcome = processor.handle(&write("/x", Value::Null)).unwrap();
    assert_that!(nodes_of(&outcome)).is_equal_to(&[updated(root, &["text"])][..]);
}

#[test]
fn update_components_refused_by_the_node_limit_changes_nothing_and_sends_no_call() {
    let mut processor = processor(true).with_state_limits(StateLimits::default().with_max_nodes(2));
    processor
        .handle(&create(
            json!([column(&["a"]), text("a", json!("A"))]),
            json!({}),
        ))
        .unwrap();
    let before = children_of(&processor);
    let error = processor
        .handle(&update(json!([column(&["a", "b", "b"]), text("b", ask())])))
        .unwrap_err();
    assert_that!(error.code()).is_equal_to(ErrorCode::ValidationFailed);
    assert_that!(children_of(&processor)).is_equal_to(before);
    assert_that!(
        processor
            .surface("s")
            .and_then(|surface| surface.component("b"))
            .is_none()
    )
    .is_true();
    assert_that!(processor.calls.in_flight()).is_equal_to(0);
    assert_that!(processor.take_changes().nodes.is_empty()).is_true();
}

#[test]
fn update_components_sends_the_calls_its_new_bindings_ask_for_once_committed() {
    let mut processor = built(json!([text("root", json!("a"))]), json!({}));
    let outcome = processor
        .handle(&update(json!([text("root", ask())])))
        .unwrap();
    assert_that!(outcome.outbound.len()).is_equal_to(1);
    let root = processor.root("s").unwrap();
    let tree = processor.trees.get("s").unwrap();
    assert_that!(tree.waiting_on(&ask_key())).is_equal_to(vec![root]);
}

#[test]
fn update_components_dropping_a_call_binding_unwatches_the_call() {
    let mut processor = built(json!([text("root", ask())]), json!({}));
    processor
        .handle(&update(json!([text("root", json!("plain"))])))
        .unwrap();
    let tree = processor.trees.get("s").unwrap();
    assert_that!(tree.waiting_on(&ask_key()).is_empty()).is_true();
}

#[test]
fn update_components_two_nodes_wanting_one_call_send_it_once() {
    let mut processor = built(
        json!([
            column(&["a", "b"]),
            text("a", json!("A")),
            text("b", json!("B"))
        ]),
        json!({}),
    );
    let outcome = processor
        .handle(&update(json!([text("a", ask()), text("b", ask())])))
        .unwrap();
    assert_that!(outcome.outbound.len()).is_equal_to(1);
}

#[test]
fn update_components_without_nodes_reports_no_node_change() {
    let mut processor = processor(false);
    processor
        .handle(&create(json!([text("root", json!("a"))]), json!({})))
        .unwrap();
    let outcome = processor
        .handle(&update(json!([text("root", json!("b"))])))
        .unwrap();
    assert_that!(nodes_of(&outcome).is_empty()).is_true();
}

/// A root column over column `a` over text `b`, which reads `/x`.
fn nested() -> MessageProcessor {
    built(
        json!([
            column(&["a"]),
            {"id": "a", "component": "Column", "children": ["b"]},
            text("b", json!({"@path": "/x"}))
        ]),
        json!({"x": "1"}),
    )
}

#[test]
fn update_components_replacing_a_parent_drops_its_subtree_from_every_index() {
    let mut processor = nested();
    let a = children_of(&processor)[0];
    let b = match processor
        .node("s", a)
        .and_then(|node| node.prop("children"))
    {
        Some(Prop::Nodes(ids)) => ids[0],
        other => panic!("no children: {other:?}"),
    };
    let outcome = processor
        .handle(&update(json!([
            {"id": "a", "component": "Check", "value": true}
        ])))
        .unwrap();
    let tree = processor.trees.get("s").unwrap();
    assert_that!(tree.node(b).is_none()).is_true();
    assert_that!(tree.parent(b)).is_none();
    assert_that!(tree.of_component("b").count()).is_equal_to(0);
    assert_that!(
        nodes_of(&outcome)
            .iter()
            .filter(|change| matches!(change, NodeChange::Destroyed { node, .. } if *node == b))
            .count()
    )
    .is_equal_to(1);
    // The destroyed node read `/x`: nothing is left to refresh when it changes.
    let outcome = processor.handle(&write("/x", json!("2"))).unwrap();
    assert_that!(nodes_of(&outcome).is_empty()).is_true();
}

#[test]
fn update_components_sending_a_replaced_parent_and_its_child_destroys_the_child_once() {
    let mut processor = nested();
    let a = children_of(&processor)[0];
    let outcome = processor
        .handle(&update(json!([
            {"id": "a", "component": "Check", "value": true},
            text("b", json!("new"))
        ])))
        .unwrap();
    let destroyed = nodes_of(&outcome)
        .iter()
        .filter(|change| matches!(change, NodeChange::Destroyed { .. }))
        .count();
    assert_that!(destroyed).is_equal_to(2);
    assert_that!(processor.trees.get("s").unwrap().node(a).is_none()).is_true();
    assert_that!(processor.trees.get("s").unwrap().len()).is_equal_to(2);
}
