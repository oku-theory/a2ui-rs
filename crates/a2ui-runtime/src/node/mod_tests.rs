use serde_json::json;
use speculoos::prelude::*;

use super::*;

fn node(props: Vec<(String, Prop)>) -> Node {
    Node {
        id: NodeIds::default().next(),
        component_id: "c".to_owned(),
        instance_id: "c".to_owned(),
        kind: Some("Text".to_owned()),
        state: NodeState::Resolved,
        data_path: Pointer::root(),
        props,
        metadata: None,
        accessibility: None,
        validation: None,
        items: Vec::new(),
    }
}

#[test]
fn prop_finds_the_named_property() {
    let node = node(vec![
        ("a".to_owned(), Prop::Plain(json!(1))),
        ("b".to_owned(), Prop::Plain(json!(2))),
    ]);
    assert_that!(node.prop("b").cloned()).is_equal_to(Some(Prop::Plain(json!(2))));
}

#[test]
fn prop_of_an_unknown_name_is_none() {
    assert_that!(node(vec![]).prop("a")).is_none();
}
