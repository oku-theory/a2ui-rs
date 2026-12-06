use super::*;
use crate::NodeChange;

fn with_metadata(text: &str, metadata: Option<Value>) -> Value {
    let mut component = json!({"id": "root", "component": "Text", "text": text});
    if let Some(metadata) = metadata {
        component["metadata"] = metadata;
    }
    component
}

fn update(component: Value) -> AgentMessage {
    message(json!({"version": V, "updateComponents": {"surfaceId": "s",
        "components": [component]}}))
}

fn changes(outcome: &Outcome) -> Vec<(Vec<String>, bool)> {
    outcome
        .changes
        .nodes
        .iter()
        .filter_map(|change| match change {
            NodeChange::Updated {
                props, metadata, ..
            } => Some((props.clone(), *metadata)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_node_carries_its_components_metadata_apart_from_its_props() {
    let metadata = json!({"extensions": {"com_example_trace": "t1"}});
    let processor = built(
        json!([with_metadata("a", Some(metadata.clone()))]),
        json!({}),
    );
    let root = root_of(&processor);
    assert_that!(root.metadata.clone()).is_equal_to(Some(metadata));
    assert_that!(root.prop("metadata")).is_none();
}

#[test]
fn a_component_without_metadata_gives_its_node_none() {
    let processor = built(json!([with_metadata("a", None)]), json!({}));
    assert_that!(root_of(&processor).metadata.clone()).is_none();
}

#[test]
fn a_metadata_only_update_emits_metadata_and_no_prop() {
    let mut processor = built(
        json!([with_metadata("a", Some(json!({"extensions": {"x_a": 1}})))]),
        json!({}),
    );
    let root = processor.root("s").unwrap();
    let outcome = processor
        .handle(&update(with_metadata(
            "a",
            Some(json!({"extensions": {"x_a": 2}})),
        )))
        .unwrap();
    assert_that!(changes(&outcome)).is_equal_to(vec![(Vec::new(), true)]);
    assert_that!(processor.root("s")).is_equal_to(Some(root));
}

#[test]
fn an_update_omitting_metadata_clears_it() {
    let mut processor = built(
        json!([with_metadata("a", Some(json!({"extensions": {"x_a": 1}})))]),
        json!({}),
    );
    let outcome = processor.handle(&update(with_metadata("a", None))).unwrap();
    assert_that!(changes(&outcome)).is_equal_to(vec![(Vec::new(), true)]);
    assert_that!(root_of(&processor).metadata.clone()).is_none();
}

#[test]
fn props_and_metadata_changing_together_emit_each_once() {
    let mut processor = built(json!([with_metadata("a", None)]), json!({}));
    let outcome = processor
        .handle(&update(with_metadata(
            "b",
            Some(json!({"extensions": {"x_a": 1}})),
        )))
        .unwrap();
    assert_that!(changes(&outcome)).is_equal_to(vec![(vec!["text".to_owned()], true)]);
}

#[test]
fn metadata_appearing_on_a_node_without_any_emits_it() {
    let mut processor = built(json!([with_metadata("a", None)]), json!({}));
    let id = root_of(&processor).id;
    let outcome = processor
        .handle(&update(with_metadata(
            "a",
            Some(json!({"extensions": {"x_a": 1}})),
        )))
        .unwrap();
    assert_that!(outcome.changes.nodes.len()).is_equal_to(1);
    assert_that!(matches!(
        &outcome.changes.nodes[0],
        NodeChange::Updated { node, props, metadata: true, .. } if *node == id && props.is_empty()
    ))
    .is_true();
    assert_that!(root_of(&processor).metadata.is_some()).is_true();
}

#[test]
fn resending_the_same_metadata_emits_nothing() {
    let metadata = json!({"extensions": {"x_a": 1}});
    let mut processor = built(
        json!([with_metadata("a", Some(metadata.clone()))]),
        json!({}),
    );
    let outcome = processor
        .handle(&update(with_metadata("a", Some(metadata))))
        .unwrap();
    assert_that!(outcome.changes.nodes.is_empty()).is_true();
}

#[test]
fn an_unknown_type_node_carries_metadata_and_follows_its_updates() {
    let widget = |metadata: Option<Value>| {
        let mut component = json!({"id": "root", "component": "Widget"});
        if let Some(metadata) = metadata {
            component["metadata"] = metadata;
        }
        component
    };
    let mut processor = processor(true);
    processor
        .handle(&create(
            json!([widget(Some(json!({"extensions": {"x_a": 1}})))]),
            json!({}),
        ))
        .unwrap();
    let root = root_of(&processor);
    assert_that!(root.state).is_equal_to(NodeState::UnknownType);
    assert_that!(root.metadata.clone()).is_equal_to(Some(json!({"extensions": {"x_a": 1}})));
    let outcome = processor
        .handle(&update(widget(Some(json!({"extensions": {"x_a": 2}})))))
        .unwrap();
    assert_that!(changes(&outcome)).is_equal_to(vec![(Vec::new(), true)]);
    assert_that!(root_of(&processor).metadata.clone())
        .is_equal_to(Some(json!({"extensions": {"x_a": 2}})));
}

#[test]
fn a_nested_child_carries_its_own_metadata() {
    let processor = built(
        json!([{"id": "root", "component": "Box", "child": "t"},
               {"id": "t", "component": "Text", "text": "a",
                "metadata": {"extensions": {"x_a": 1}}}]),
        json!({}),
    );
    let root = root_of(&processor);
    assert_that!(root.metadata.clone()).is_none();
    assert_that!(child(&processor, root, "child").metadata.clone())
        .is_equal_to(Some(json!({"extensions": {"x_a": 1}})));
}
