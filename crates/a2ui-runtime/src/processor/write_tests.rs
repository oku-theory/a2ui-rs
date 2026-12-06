use super::*;
use crate::{Category, ChangeSet, NodeChange, NodeId};

/// The children of the root `Column`.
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
        props: props.iter().map(|name| (*name).to_owned()).collect(),
        metadata: false,
        validation: false,
    }
}

/// A column of one `Text` per item of `/people`, and a `Text` reading `/people/0/name` by hand.
fn people() -> MessageProcessor {
    built(
        json!([
            {"id": "root", "component": "Column",
             "children": {"path": "/people", "componentId": "name"}},
            {"id": "name", "component": "Text", "text": {"@path": "name"}}]),
        json!({"people": [{"name": "Ada"}, {"name": "Lin"}]}),
    )
}

fn value_of(processor: &MessageProcessor, node: NodeId) -> Value {
    match processor.node("s", node).and_then(|node| node.prop("text")) {
        Some(Prop::Binding { value, .. }) => value.clone(),
        other => panic!("not a binding: {other:?}"),
    }
}

#[test]
fn write_stores_the_value_below_the_items_own_path_and_updates_only_that_node() {
    let mut processor = people();
    let items = children_of(&processor);
    let outcome = processor
        .write("s", items[0], "text", json!("Grace"))
        .unwrap();
    assert_that!(
        processor
            .surface("s")
            .unwrap()
            .data_model()
            .get(&Pointer::parse("/people").unwrap())
            .cloned()
    )
    .is_equal_to(Some(json!([{"name": "Grace"}, {"name": "Lin"}])));
    assert_that!(outcome.changes.nodes).is_equal_to(vec![updated(items[0], &["text"])]);
    assert_that!(value_of(&processor, items[0])).is_equal_to(json!("Grace"));
    assert_that!(value_of(&processor, items[1])).is_equal_to(json!("Lin"));
    assert_that!(children_of(&processor)).is_equal_to(items);
}

#[test]
fn write_reports_its_path_and_drains_the_queue() {
    let mut processor = people();
    let items = children_of(&processor);
    let outcome = processor
        .write("s", items[1], "text", json!("Zed"))
        .unwrap();
    assert_that!(outcome.changes.paths).is_equal_to(vec![(
        "s".to_owned(),
        Pointer::parse("/people/1/name").unwrap(),
    )]);
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn write_refreshes_every_node_reading_the_path() {
    let mut processor = built(
        json!([{"id": "root", "component": "Column", "children": ["a", "b"]},
               {"id": "a", "component": "Text", "text": {"@path": "/x"}},
               {"id": "b", "component": "Text", "text": {"@path": "/x"}}]),
        json!({"x": "one"}),
    );
    let (a, b) = match children_of(&processor)[..] {
        [a, b] => (a, b),
        _ => panic!("two children"),
    };
    let outcome = processor.write("s", a, "text", json!("two")).unwrap();
    assert_that!(outcome.changes.nodes)
        .is_equal_to(vec![updated(a, &["text"]), updated(b, &["text"])]);
}

#[test]
fn write_of_the_same_value_changes_no_node() {
    let mut processor = people();
    let items = children_of(&processor);
    let outcome = processor
        .write("s", items[0], "text", json!("Ada"))
        .unwrap();
    assert_that!(outcome.changes.nodes).is_empty();
}

#[test]
fn write_of_null_deletes_the_value() {
    let mut processor = people();
    let items = children_of(&processor);
    let outcome = processor.write("s", items[0], "text", Value::Null).unwrap();
    assert_that!(value_of(&processor, items[0])).is_equal_to(json!(""));
    assert_that!(outcome.changes.nodes).is_equal_to(vec![updated(items[0], &["text"])]);
    let path = Pointer::parse("/people/0/name").unwrap();
    let model = processor.surface("s").unwrap().data_model();
    assert_that!(model.get(&path).cloned()).is_none();
}

#[rstest]
#[case::literal(json!({"id": "root", "component": "Text", "text": "hi"}), "text")]
#[case::call(
    json!({"id": "root", "component": "Text", "text": {"@call": "same", "args": {"value": {"@path": "/x"}}}}),
    "text"
)]
#[case::plain_property(json!({"id": "root", "component": "Text", "text": {"@path": "/x"}, "variant": "h1"}), "variant")]
#[case::absent_property(json!({"id": "root", "component": "Text", "text": {"@path": "/x"}}), "variant")]
fn write_to_a_property_that_is_not_a_bare_path_is_refused(
    #[case] component: Value,
    #[case] property: &str,
) {
    let mut processor = built(json!([component]), json!({"x": "one"}));
    let root = processor.root("s").unwrap();
    let error = processor
        .write("s", root, property, json!("two"))
        .unwrap_err();
    assert_that!(error.category()).is_equal_to(Category::Validation);
    assert_that!(error.to_string()).contains("is not a bare path binding");
    assert_that!(error.surface_id()).is_equal_to(Some("s"));
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn write_to_an_unknown_surface_is_refused() {
    let mut processor = people();
    let items = children_of(&processor);
    let error = processor
        .write("other", items[0], "text", json!("x"))
        .unwrap_err();
    assert_that!(error.category()).is_equal_to(Category::Integrity);
    assert_that!(error.to_string()).contains("Surface not found");
}

#[test]
fn write_to_a_node_the_tree_no_longer_holds_is_refused() {
    let mut processor = people();
    let items = children_of(&processor);
    processor.dispose_surface("s");
    let error = processor
        .write("s", items[0], "text", json!("x"))
        .unwrap_err();
    assert_that!(error.category()).is_equal_to(Category::Integrity);
    assert_that!(error.to_string()).contains("not found on the surface");
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn write_past_the_data_model_limit_is_refused_and_changes_nothing() {
    let mut processor =
        processor(true).with_state_limits(StateLimits::default().with_max_data_model_nodes(8));
    processor
        .handle(&create(
            json!([{"id": "root", "component": "Text", "text": {"@path": "/x"}}]),
            json!({"x": "one"}),
        ))
        .unwrap();
    let root = processor.root("s").unwrap();
    let error = processor
        .write("s", root, "text", json!([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]))
        .unwrap_err();
    assert_that!(error.to_string()).contains("limit");
    assert_that!(value_of(&processor, root)).is_equal_to(json!("one"));
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn write_of_the_same_value_changes_no_node_and_still_reports_its_path() {
    let mut processor = people();
    let items = children_of(&processor);
    let outcome = processor
        .write("s", items[0], "text", json!("Ada"))
        .unwrap();
    assert_that!(outcome.changes.nodes).is_empty();
    assert_that!(outcome.changes.paths).is_equal_to(vec![(
        "s".to_owned(),
        Pointer::parse("/people/0/name").unwrap(),
    )]);
}

#[test]
fn write_to_a_path_nothing_else_reads_refreshes_no_other_node() {
    let mut processor = built(
        json!([{"id": "root", "component": "Column", "children": ["a", "b"]},
               {"id": "a", "component": "Text", "text": {"@path": "/x"}},
               {"id": "b", "component": "Text", "text": {"@path": "/y"}}]),
        json!({"x": "one", "y": "two"}),
    );
    let (a, b) = match children_of(&processor)[..] {
        [a, b] => (a, b),
        _ => panic!("two children"),
    };
    let outcome = processor.write("s", a, "text", json!("three")).unwrap();
    assert_that!(outcome.changes.nodes).is_equal_to(vec![updated(a, &["text"])]);
    assert_that!(value_of(&processor, b)).is_equal_to(json!("two"));
}

/// A node `a` bound to `/tpl`, and a node `b` whose text is `/tpl` parsed as a template.
fn template_from_data() -> MessageProcessor {
    built(
        json!([{"id": "root", "component": "Column", "children": ["a", "b"]},
               {"id": "a", "component": "Text", "text": {"@path": "/tpl"}},
               {"id": "b", "component": "Text",
                "text": {"@call": "fmt", "args": {"value": {"@path": "/tpl"}}}}]),
        json!({"tpl": "Hi ${/name}", "name": "Ada"}),
    )
}

#[test]
fn write_of_text_that_does_not_parse_as_a_template_is_refused_and_undone() {
    let mut processor = template_from_data();
    let (a, b) = match children_of(&processor)[..] {
        [a, b] => (a, b),
        _ => panic!("two children"),
    };
    let error = processor
        .write("s", a, "text", json!("Hi ${/name"))
        .unwrap_err();
    assert_that!(error.category()).is_equal_to(Category::Validation);
    assert_that!(error.to_string()).contains("Invalid template");
    assert_that!(value_of(&processor, a)).is_equal_to(json!("Hi ${/name}"));
    assert_that!(value_of(&processor, b)).is_equal_to(json!("Hi Ada"));
    let tpl = Pointer::parse("/tpl").unwrap();
    let model = processor.surface("s").unwrap().data_model();
    assert_that!(model.get(&tpl).cloned()).is_equal_to(Some(json!("Hi ${/name}")));
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn write_that_grows_a_template_past_the_node_limit_is_refused_and_undone() {
    let mut processor = processor(true).with_state_limits(StateLimits::default().with_max_nodes(4));
    processor
        .handle(&create(
            json!([{"id": "root", "component": "Column", "children": ["a", "list"]},
                   {"id": "a", "component": "Text", "text": {"@path": "/xs"}},
                   {"id": "list", "component": "Column",
                    "children": {"path": "/xs", "componentId": "t"}},
                   {"id": "t", "component": "Text", "text": {"@path": "n"}}]),
            json!({"xs": [{"n": "a"}]}),
        ))
        .unwrap();
    let a = children_of(&processor)[0];
    let error = processor
        .write("s", a, "text", json!([{"n": "a"}, {"n": "b"}]))
        .unwrap_err();
    assert_that!(error.to_string()).contains("limit");
    let xs = Pointer::parse("/xs").unwrap();
    let model = processor.surface("s").unwrap().data_model();
    assert_that!(model.get(&xs).cloned()).is_equal_to(Some(json!([{"n": "a"}])));
    assert_that!(processor.take_changes()).is_equal_to(ChangeSet::default());
}

#[test]
fn a_refused_refresh_after_a_deletion_puts_the_value_back() {
    let mut processor = people();
    let path = Pointer::parse("/people/0/name").unwrap();
    let write = {
        let model = processor.surfaces.get_mut("s").unwrap().data_model_mut();
        model.set(&path, Value::Null).unwrap().unwrap()
    };
    processor.restore("s", &path, None, &write);
    let model = processor.surface("s").unwrap().data_model();
    assert_that!(model.get(&path).cloned()).is_equal_to(Some(json!("Ada")));
}

#[test]
fn write_through_a_processor_without_nodes_names_the_missing_node() {
    // An id from a processor that has nodes: this one holds none.
    let node = children_of(&people())[0];
    let mut processor = processor(false);
    processor
        .handle(&create(
            json!([{"id": "root", "component": "Text", "text": {"@path": "/x"}}]),
            json!({}),
        ))
        .unwrap();
    let error = processor.write("s", node, "text", json!("x")).unwrap_err();
    assert_that!(error.category()).is_equal_to(Category::Integrity);
    assert_that!(error.to_string())
        .is_equal_to(format!("Node {} not found on the surface", node.get()));
}
