use super::*;
use crate::{Category, NodeChange, NodeId};

/// An `updateDataModel` for surface `s`.
fn write(path: &str, value: Value) -> AgentMessage {
    message(
        json!({"version": V, "updateDataModel": {"surfaceId": "s", "path": path, "value": value}}),
    )
}

/// An `updateComponents` for surface `s`.
fn update(components: Value) -> AgentMessage {
    message(json!({"version": V, "updateComponents": {"surfaceId": "s", "components": components}}))
}

fn list(path: &str, id: &str) -> Value {
    json!({"id": "root", "component": "Column", "children": {"path": path, "componentId": id}})
}

fn text(id: &str, text: Value) -> Value {
    json!({"id": id, "component": "Text", "text": text})
}

fn children_of(processor: &MessageProcessor, node: &Node) -> Vec<NodeId> {
    match node.prop("children") {
        Some(Prop::Nodes(ids)) => ids.clone(),
        other => panic!("no children: {other:?}"),
    }
    .into_iter()
    .inspect(|id| assert!(processor.node("s", *id).is_some()))
    .collect()
}

fn node(processor: &MessageProcessor, id: NodeId) -> &Node {
    processor.node("s", id).expect("a node")
}

fn value_of(node: &Node, prop: &str) -> Value {
    match node.prop(prop) {
        Some(Prop::Binding { value, .. }) => value.clone(),
        other => panic!("not a binding: {other:?}"),
    }
}

fn path(path: &str) -> Pointer {
    Pointer::parse(path).unwrap()
}

#[test]
fn template_expands_one_node_per_item_in_its_own_scope() {
    let processor = built(
        json!([
            list("/people", "who"),
            text("who", json!({"@path": "name"}))
        ]),
        json!({"people": [{"name": "Ada"}, {"name": "Lin"}]}),
    );
    let kids = children_of(&processor, root_of(&processor));
    assert_that!(kids.len()).is_equal_to(2);
    assert_that!(kids[0]).is_not_equal_to(kids[1]);
    let first = node(&processor, kids[0]);
    assert_that!(first.component_id.as_str()).is_equal_to("who");
    assert_that!(first.instance_id.as_str()).is_equal_to("who_0");
    assert_that!(first.data_path.clone()).is_equal_to(path("/people/0"));
    assert_that!(first.prop("text").cloned()).is_equal_to(Some(Prop::Binding {
        value: json!("Ada"),
        write: Some(path("/people/0/name")),
    }));
    let second = node(&processor, kids[1]);
    assert_that!(second.instance_id.as_str()).is_equal_to("who_1");
    assert_that!(value_of(second, "text")).is_equal_to(json!("Lin"));
}

#[test]
fn template_path_is_relative_to_the_node_it_sits_on() {
    let processor = built(
        json!([list("people", "who"), text("who", json!({"@path": ""}))]),
        json!({"people": ["Ada"]}),
    );
    let kids = children_of(&processor, root_of(&processor));
    assert_that!(node(&processor, kids[0]).data_path.clone()).is_equal_to(path("/people/0"));
}

#[test]
fn index_reads_the_position_in_the_template() {
    let processor = built(
        json!([
            list("/xs", "who"),
            text("who", json!({"@call": "@index", "args": {"offset": 1}}))
        ]),
        json!({"xs": ["a", "b", "c"]}),
    );
    let kids = children_of(&processor, root_of(&processor));
    let found: Vec<Value> = kids
        .iter()
        .map(|id| value_of(node(&processor, *id), "text"))
        .collect();
    assert_that!(found).is_equal_to(vec![json!("1"), json!("2"), json!("3")]);
}

#[test]
fn descendants_of_an_item_inherit_its_scope_and_suffix() {
    let processor = built(
        json!([list("/xs", "row"),
               {"id": "row", "component": "Column", "children": ["leaf"]},
               text("leaf", json!({"@path": ""}))]),
        json!({"xs": ["a", "b"]}),
    );
    let row = node(&processor, children_of(&processor, root_of(&processor))[1]);
    let leaf = node(&processor, children_of(&processor, row)[0]);
    assert_that!(leaf.instance_id.as_str()).is_equal_to("leaf_1");
    assert_that!(leaf.data_path.clone()).is_equal_to(path("/xs/1"));
    assert_that!(value_of(leaf, "text")).is_equal_to(json!("b"));
}

#[test]
fn nested_templates_suffix_the_outer_index_then_the_inner() {
    let processor = built(
        json!([list("/rows", "row"),
               {"id": "row", "component": "Column",
                "children": {"path": "cells", "componentId": "cell"}},
               text("cell", json!({"@call": "@index", "args": {}}))]),
        json!({"rows": [{"cells": [1, 2]}, {"cells": [3, 4]}]}),
    );
    let rows = children_of(&processor, root_of(&processor));
    let cells = children_of(&processor, node(&processor, rows[1]));
    let last = node(&processor, cells[0]);
    assert_that!(last.instance_id.as_str()).is_equal_to("cell_1_0");
    assert_that!(last.data_path.clone()).is_equal_to(path("/rows/1/cells/0"));
    let second = node(&processor, cells[1]);
    assert_that!(second.instance_id.as_str()).is_equal_to("cell_1_1");
    assert_that!(value_of(second, "text")).is_equal_to(json!("1"));
}

#[rstest]
#[case::missing(json!({}))]
#[case::object(json!({"people": {"0": "Ada"}}))]
#[case::string(json!({"people": "Ada"}))]
#[case::null(json!({"people": null}))]
fn template_over_a_non_array_expands_to_nothing(#[case] data: Value) {
    let processor = built(
        json!([list("/people", "who"), text("who", json!("x"))]),
        data,
    );
    assert_that!(root_of(&processor).prop("children").cloned())
        .is_equal_to(Some(Prop::Nodes(vec![])));
}

#[test]
fn a_child_listed_twice_in_an_item_makes_two_nodes_there() {
    let processor = built(
        json!([list("/xs", "row"),
               {"id": "row", "component": "Column", "children": ["leaf", "leaf"]},
               text("leaf", json!({"@path": ""}))]),
        json!({"xs": ["a"]}),
    );
    let row = node(&processor, children_of(&processor, root_of(&processor))[0]);
    let leaves = children_of(&processor, row);
    assert_that!(leaves.len()).is_equal_to(2);
    assert_that!(leaves[0]).is_not_equal_to(leaves[1]);
    assert_that!(node(&processor, leaves[1]).data_path.clone()).is_equal_to(path("/xs/0"));
}

#[test]
fn appending_an_item_creates_a_node_and_keeps_the_others() {
    let mut processor = built(
        json!([list("/xs", "who"), text("who", json!({"@path": ""}))]),
        json!({"xs": ["a", "b"]}),
    );
    let root = root_of(&processor).id;
    let before = children_of(&processor, root_of(&processor));
    let outcome = processor
        .handle(&write("/xs", json!(["a", "b", "c"])))
        .unwrap();
    let after = children_of(&processor, root_of(&processor));
    assert_that!(after[..2].to_vec()).is_equal_to(before);
    assert_that!(outcome.changes.nodes).is_equal_to(vec![
        NodeChange::Created {
            surface: "s".to_owned(),
            node: after[2],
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
    assert_that!(value_of(node(&processor, after[2]), "text")).is_equal_to(json!("c"));
}

#[test]
fn inserting_an_item_shifts_the_data_under_later_positions() {
    let mut processor = built(
        json!([list("/xs", "who"), text("who", json!({"@path": ""}))]),
        json!({"xs": ["a", "b"]}),
    );
    let before = children_of(&processor, root_of(&processor));
    let outcome = processor
        .handle(&write("/xs", json!(["a", "new", "b"])))
        .unwrap();
    let after = children_of(&processor, root_of(&processor));
    assert_that!(after[..2].to_vec()).is_equal_to(before.clone());
    assert_that!(value_of(node(&processor, before[1]), "text")).is_equal_to(json!("new"));
    let updated: Vec<NodeId> = outcome
        .changes
        .nodes
        .iter()
        .filter_map(|change| match change {
            NodeChange::Updated { node, .. } => Some(*node),
            _ => None,
        })
        .collect();
    assert_that!(updated).is_equal_to(vec![root_of(&processor).id, before[1]]);
}

#[test]
fn removing_the_tail_destroys_those_nodes_once() {
    let mut processor = built(
        json!([list("/xs", "who"), text("who", json!({"@path": ""}))]),
        json!({"xs": ["a", "b", "c"]}),
    );
    let before = children_of(&processor, root_of(&processor));
    let outcome = processor.handle(&write("/xs", json!(["a"]))).unwrap();
    let destroyed: Vec<NodeId> = outcome
        .changes
        .nodes
        .iter()
        .filter_map(|change| match change {
            NodeChange::Destroyed { node, .. } => Some(*node),
            _ => None,
        })
        .collect();
    assert_that!(destroyed).is_equal_to(before[1..].to_vec());
    assert_that!(children_of(&processor, root_of(&processor))).is_equal_to(before[..1].to_vec());
    assert_that!(processor.node("s", before[2]).is_none()).is_true();
}

#[test]
fn writing_one_item_updates_only_its_node() {
    let mut processor = built(
        json!([list("/xs", "who"), text("who", json!({"@path": ""}))]),
        json!({"xs": ["a", "b"]}),
    );
    let kids = children_of(&processor, root_of(&processor));
    let outcome = processor.handle(&write("/xs/1", json!("z"))).unwrap();
    assert_that!(outcome.changes.nodes).is_equal_to(vec![NodeChange::Updated {
        surface: "s".to_owned(),
        node: kids[1],
        props: vec!["text".to_owned()],
        metadata: false,
        accessibility: false,
        validation: false,
    }]);
}

#[test]
fn a_template_item_replaced_by_a_new_definition_updates_every_instance() {
    let mut processor = built(
        json!([list("/xs", "who"), text("who", json!({"@path": ""}))]),
        json!({"xs": ["a", "b"]}),
    );
    let kids = children_of(&processor, root_of(&processor));
    let outcome = processor
        .handle(&update(json!([text("who", json!("fixed"))])))
        .unwrap();
    let updated: Vec<NodeId> = outcome
        .changes
        .nodes
        .iter()
        .filter_map(|change| match change {
            NodeChange::Updated { node, .. } => Some(*node),
            _ => None,
        })
        .collect();
    assert_that!(updated).is_equal_to(kids.clone());
    assert_that!(children_of(&processor, root_of(&processor))).is_equal_to(kids);
}

#[test]
fn a_template_array_arriving_later_fills_the_children() {
    let mut processor = built(
        json!([list("/xs", "who"), text("who", json!({"@path": ""}))]),
        json!({}),
    );
    processor.handle(&write("/xs", json!(["a"]))).unwrap();
    let kids = children_of(&processor, root_of(&processor));
    assert_that!(kids.len()).is_equal_to(1);
    assert_that!(value_of(node(&processor, kids[0]), "text")).is_equal_to(json!("a"));
}

#[test]
fn template_over_the_node_limit_is_refused_while_expanding() {
    let mut processor = processor(true).with_state_limits(StateLimits::default().with_max_nodes(3));
    let error = processor
        .handle(&create(
            json!([list("/xs", "who"), text("who", json!("x"))]),
            json!({"xs": [1, 2, 3]}),
        ))
        .unwrap_err();
    assert_that!(error.to_string()).is_equal_to("Node limit of 3 exceeded".to_owned());
    assert_that!(processor.surface("s").is_none()).is_true();
}

#[test]
fn write_that_grows_a_template_past_the_node_limit_is_undone() {
    let mut processor = processor(true).with_state_limits(StateLimits::default().with_max_nodes(3));
    processor
        .handle(&create(
            json!([list("/xs", "who"), text("who", json!({"@path": ""}))]),
            json!({"xs": ["a"]}),
        ))
        .unwrap();
    let before = children_of(&processor, root_of(&processor));
    let error = processor
        .handle(&write("/xs", json!(["a", "b", "c"])))
        .unwrap_err();
    assert_that!(error.to_string()).is_equal_to("Node limit of 3 exceeded".to_owned());
    let model = processor.surface("s").unwrap().data_model();
    assert_that!(model.get(&path("/xs")).cloned()).is_equal_to(Some(json!(["a"])));
    assert_that!(children_of(&processor, root_of(&processor))).is_equal_to(before);
    assert_that!(processor.take_changes().nodes.is_empty()).is_true();
}

#[test]
fn index_outside_a_template_refuses_the_message_as_a_validation_error() {
    let mut processor = processor(true);
    let error = processor
        .handle(&create(
            json!([text("root", json!({"@call": "@index", "args": {}}))]),
            json!({}),
        ))
        .unwrap_err();
    assert_that!(error.category()).is_equal_to(Category::Validation);
    assert_that!(error.to_string()).is_equal_to(
        "@index function can only be evaluated inside a collection template iteration scope."
            .to_owned(),
    );
    assert_that!(processor.surface("s").is_none()).is_true();
}

#[test]
fn a_string_binding_is_coerced_to_text() {
    let processor = built(
        json!([
            {"id": "root", "component": "Column", "children": ["n", "z", "o", "m", "b"]},
            text("n", json!({"@path": "/num"})),
            text("z", json!({"@path": "/nil"})),
            text("o", json!({"@path": "/obj"})),
            text("m", json!({"@path": "/missing"})),
            text("b", json!({"@path": "/flag"})),
        ]),
        json!({"num": 3, "nil": null, "obj": {"a": 1}, "flag": false}),
    );
    let values: Vec<Value> = children_of(&processor, root_of(&processor))
        .into_iter()
        .map(|id| value_of(node(&processor, id), "text"))
        .collect();
    assert_that!(values).is_equal_to(vec![
        json!("3"),
        json!(""),
        json!("{\"a\":1}"),
        json!(""),
        json!("false"),
    ]);
}

#[test]
fn a_template_path_that_is_no_pointer_refuses_the_message() {
    let mut processor = processor(true);
    let result = processor.handle(&create(
        json!([list("/a~2b", "who"), text("who", json!("x"))]),
        json!({}),
    ));
    assert_that!(result.is_err()).is_true();
}

#[test]
fn a_template_missing_a_part_is_refused_by_the_schema() {
    for template in [json!({"path": "/xs"}), json!({"componentId": "who"})] {
        let mut processor = processor(true);
        let result = processor.handle(&create(
            json!([
                {"id": "root", "component": "Column", "children": template},
                text("who", json!("x")),
            ]),
            json!({"xs": ["a"]}),
        ));
        assert_that!(result.is_err()).is_true();
    }
}

#[test]
fn index_nested_in_a_call_outside_a_template_refuses_the_message() {
    let mut processor = processor(true);
    let error = processor
        .handle(&create(
            json!([text(
                "root",
                json!({"@call": "same", "args": {"value": {"@call": "@index", "args": {}}}})
            )]),
            json!({}),
        ))
        .unwrap_err();
    assert_that!(error.category()).is_equal_to(Category::Validation);
}

#[test]
fn a_boolean_a_call_returns_stays_a_boolean_in_a_string_binding() {
    let processor = built(
        json!([text(
            "root",
            json!({"@call": "same", "args": {"value": true}})
        )]),
        json!({}),
    );
    assert_that!(value_of(root_of(&processor), "text")).is_equal_to(json!(true));
}
