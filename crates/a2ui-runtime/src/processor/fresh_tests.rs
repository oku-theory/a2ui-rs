//! A tree refreshed message by message equals the tree built from nothing from the same surface.

use super::*;

/// Node `id` of surface `s` as text, its children in place of their ids, so two trees built
/// with different ids compare equal when they hold the same nodes.
fn shape(processor: &MessageProcessor, id: crate::NodeId) -> String {
    let node = processor.node("s", id).expect("a held node");
    let props: Vec<String> = node
        .props
        .iter()
        .map(|(name, prop)| format!("{name}={}", prop_shape(processor, prop)))
        .collect();
    format!(
        "{}[{}] {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        node.component_id,
        node.instance_id,
        node.kind,
        node.state,
        node.data_path,
        node.metadata,
        node.accessibility,
        node.validation,
        props
    )
}

fn prop_shape(processor: &MessageProcessor, prop: &Prop) -> String {
    match prop {
        Prop::Node(id) => format!("({})", shape(processor, *id)),
        Prop::Nodes(ids) => {
            let shapes: Vec<String> = ids.iter().map(|id| shape(processor, *id)).collect();
            format!("({})", shapes.join("; "))
        }
        Prop::List(items) => {
            let shapes: Vec<String> = items
                .iter()
                .map(|item| prop_shape(processor, item))
                .collect();
            format!("[{}]", shapes.join(", "))
        }
        Prop::Object(fields) => {
            let shapes: Vec<String> = fields
                .iter()
                .map(|(name, field)| format!("{name}: {}", prop_shape(processor, field)))
                .collect();
            format!("{{{}}}", shapes.join(", "))
        }
        other => format!("{other:?}"),
    }
}

/// The tree of `processor` as text; empty when it has no root.
fn tree(processor: &MessageProcessor) -> String {
    processor
        .root("s")
        .map_or_else(String::new, |root| shape(processor, root))
}

/// The tree a processor builds from the surface `held` holds now, in one `createSurface`.
fn rebuilt(held: &MessageProcessor) -> String {
    let surface = held.surface("s").expect("the surface");
    let components: Vec<Value> = surface.components().cloned().map(Value::Object).collect();
    let data = surface
        .data_model()
        .get(&Pointer::root())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let mut fresh = processor(true);
    fresh
        .handle(&create(Value::Array(components), data))
        .unwrap();
    tree(&fresh)
}

fn components() -> Value {
    json!([
        {"id": "root", "component": "Column", "children": ["list", "extra", "later"]},
        {"id": "list", "component": "Column",
         "children": {"componentId": "row", "path": "/rows"}},
        {"id": "row", "component": "Box", "child": "cell"},
        {"id": "cell", "component": "Text", "text": {"@path": "name"}},
        {"id": "extra", "component": "Text", "text": fmt("Hi ${/rows/0/name}")}
    ])
}

fn steps() -> Vec<(&'static str, AgentMessage)> {
    let data = |path: &str, value: Value| set(path, value);
    let comps = |list: Value| update(list);
    vec![
        ("write below an item", data("/rows/0/name", json!("Zed"))),
        ("append an item", data("/rows/2", json!({"name": "Cy"}))),
        (
            "write an item whole",
            data("/rows/1", json!({"name": "Bo2"})),
        ),
        (
            "retype the item cell",
            comps(json!([{"id": "cell", "component": "Check", "value": {"@path": "name"}}])),
        ),
        (
            "a pending child arrives",
            comps(json!([{"id": "later", "component": "Text", "text": "L"}])),
        ),
        ("replace the rows", data("/rows", json!([{"name": "Only"}]))),
        ("delete an item field", data("/rows/0/name", Value::Null)),
        ("shrink to nothing", data("/rows", json!([]))),
        (
            "grow again",
            data("/rows", json!([{"name": "A"}, {"name": "B"}])),
        ),
        (
            "the unknown type arrives",
            comps(json!([{"id": "extra", "component": "Widget"}])),
        ),
        (
            "and goes",
            comps(json!([{"id": "extra", "component": "Text", "text": "back"}])),
        ),
    ]
}

#[test]
fn refreshed_tree_equals_the_tree_built_from_the_same_surface_after_each_message() {
    let mut held = built(
        components(),
        json!({"rows": [{"name": "A"}, {"name": "B"}]}),
    );
    assert_that!(tree(&held)).is_equal_to(rebuilt(&held));
    for (name, message) in steps() {
        held.handle(&message).unwrap();
        assert_that!(tree(&held))
            .named(name)
            .is_equal_to(rebuilt(&held));
    }
}

#[test]
fn removing_components_leaves_the_tree_a_fresh_build_gives() {
    let mut held = built(components(), json!({"rows": [{"name": "A"}]}));
    for id in ["cell", "extra", "list"] {
        held.remove_component("s", id).unwrap();
        assert_that!(tree(&held))
            .named(id)
            .is_equal_to(rebuilt(&held));
    }
}
