use serde_json::{Map, Value, json};
use speculoos::prelude::*;

use super::*;

fn expected(value: Value) -> ViewTree {
    ViewTree::parse(&value, "root").unwrap()
}

fn node(id: &str, kind: &str, rendered: Value, children: Vec<DomNode>) -> DomNode {
    let Value::Object(rendered) = rendered else {
        panic!("rendered values are a mapping");
    };
    DomNode {
        id: id.to_owned(),
        kind: Some(kind.to_owned()),
        state: NodeState::Resolved,
        occupies_layout: true,
        rendered,
        children,
    }
}

fn page() -> DomNode {
    node(
        "root",
        "Column",
        json!({}),
        vec![
            node("title", "Text", json!({"text": "Hello"}), vec![]),
            node("slider", "Slider", json!({"value": 10}), vec![]),
        ],
    )
}

#[test]
fn parse_reads_structural_fields_and_keeps_the_rest_rendered() {
    let tree = expected(json!({
        "id": "root", "type": "Text", "state": "pending", "occupiesLayout": false,
        "text": "Hi", "badgeText": "Up"
    }));

    assert_that!(tree.kind).is_equal_to(Some("Text".to_owned()));
    assert_that!(tree.state).is_equal_to(Some(NodeState::Pending));
    assert_that!(tree.occupies_layout).is_equal_to(Some(false));
    assert_that!(tree.children).is_none();
    let mut rendered = Map::new();
    rendered.insert("text".to_owned(), json!("Hi"));
    rendered.insert("badgeText".to_owned(), json!("Up"));
    assert_that!(tree.rendered).is_equal_to(rendered);
}

#[test]
fn parse_without_id_is_an_error() {
    let error = ViewTree::parse(&json!({"type": "Text"}), "root").unwrap_err();

    assert_that!(error).is_equal_to("root: a view tree node needs an `id`".to_owned());
}

#[test]
fn parse_unknown_state_is_an_error() {
    let error = ViewTree::parse(&json!({"id": "a", "state": "asleep"}), "root").unwrap_err();

    assert_that!(error).is_equal_to("root: unknown node state `asleep`".to_owned());
}

#[test]
fn parse_child_error_names_the_child_address() {
    let error = ViewTree::parse(
        &json!({"id": "root", "children": [{"type": "Text"}]}),
        "root",
    )
    .unwrap_err();

    assert_that!(error).is_equal_to("root/children/0: a view tree node needs an `id`".to_owned());
}

#[test]
fn compare_matching_tree_has_no_mismatch() {
    let want = expected(json!({"id": "root", "type": "Column", "children": [
        {"id": "title", "type": "Text", "text": "Hello"},
        {"id": "slider", "value": 10.0},
    ]}));

    assert_that!(compare(&want, &page())).is_empty();
}

#[test]
fn compare_absent_children_are_not_checked() {
    let want = expected(json!({"id": "root", "type": "Column"}));

    assert_that!(compare(&want, &page())).is_empty();
}

#[test]
fn compare_reports_each_field_mismatch_at_its_address() {
    let want = expected(json!({"id": "root", "type": "Row", "children": [
        {"id": "heading", "state": "pending", "occupiesLayout": false, "text": "Bye"},
        {"id": "slider", "url": "https://example.com/x.png"},
    ]}));

    assert_that!(compare(&want, &page())).is_equal_to(vec![
        "root: type is Some(\"Column\"), expected `Row`".to_owned(),
        "root/children/0: id is `title`, expected `heading`".to_owned(),
        "root/children/0: state is Resolved, expected Pending".to_owned(),
        "root/children/0: occupiesLayout is true, expected false".to_owned(),
        "root/children/0: `text` is \"Hello\", expected \"Bye\"".to_owned(),
        "root/children/1: `url` is not rendered, expected \"https://example.com/x.png\"".to_owned(),
    ]);
}

#[test]
fn compare_child_count_mismatch_is_reported() {
    let want = expected(json!({"id": "root", "children": [{"id": "title"}]}));

    assert_that!(compare(&want, &page()))
        .is_equal_to(vec!["root: 2 children, expected 1".to_owned()]);
}

#[test]
fn compare_child_order_mismatch_is_reported() {
    let want = expected(json!({"id": "root", "children": [{"id": "slider"}, {"id": "title"}]}));

    assert_that!(compare(&want, &page())).is_equal_to(vec![
        "root/children/0: id is `title`, expected `slider`".to_owned(),
        "root/children/1: id is `slider`, expected `title`".to_owned(),
    ]);
}

#[test]
fn compare_pending_node_without_type_mismatches_an_expected_type() {
    let mut pending = node("root", "Text", json!({}), vec![]);
    pending.kind = None;
    pending.state = NodeState::Pending;
    let want = expected(json!({"id": "root", "type": "Text"}));

    assert_that!(compare(&want, &pending))
        .is_equal_to(vec!["root: type is None, expected `Text`".to_owned()]);
}
