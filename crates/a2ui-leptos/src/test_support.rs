//! Shared fixtures of the unit tests: a node-resolving processor on the basic catalog.

use std::sync::Arc;

use a2ui_runtime::{
    AgentMessage, CatalogSet, FixedClock, MessageLimits, MessageProcessor, NodeChange, NodeId,
    NodeState, Outcome, Prop,
};
use serde_json::{Value, json};

use crate::view::NodeView;

/// A processor that resolves nodes, on the basic catalog.
pub(crate) fn processor() -> MessageProcessor {
    let mut catalogs = CatalogSet::new();
    catalogs
        .insert(a2ui_catalog_basic::fresh_catalog().expect("the basic catalog loads"))
        .expect("one catalog");
    MessageProcessor::new(catalogs, Arc::new(FixedClock::default())).with_nodes(true)
}

/// Applies `value` as one agent message.
pub(crate) fn handle(processor: &mut MessageProcessor, value: Value) -> Outcome {
    let message = AgentMessage::from_json(&value, &MessageLimits::default()).expect("a message");
    processor.handle(&message).expect("the message applies")
}

/// Surface `s`: a column of the texts `a` (bound to `/a`) and `b` (literal `B`).
pub(crate) fn create() -> Value {
    json!({"version": "1.0", "createSurface": {
        "surfaceId": "s", "catalogId": a2ui_catalog_basic::CATALOG_ID,
        "dataModel": {"a": "A"},
        "components": [
            {"id": "root", "component": "Column", "children": ["a", "b"]},
            {"id": "a", "component": "Text", "text": {"@path": "/a"}},
            {"id": "b", "component": "Text", "text": "B"}]}})
}

/// Component `b` turned into a divider: its text node is destroyed, a new node made.
pub(crate) fn drop_b() -> Value {
    json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": [
        {"id": "b", "component": "Divider"}]}})
}

/// A data write to `/a`.
pub(crate) fn write_a(value: &str) -> Value {
    json!({"version": "1.0", "updateDataModel": {"surfaceId": "s", "path": "/a", "value": value}})
}

/// The root of surface `s` and its children, in order.
pub(crate) fn tree(processor: &MessageProcessor) -> Vec<NodeId> {
    let root = processor.root("s").expect("a root");
    let Some(Prop::Nodes(children)) = processor
        .node("s", root)
        .and_then(|node| node.prop("children"))
    else {
        panic!("the column has no children");
    };
    std::iter::once(root)
        .chain(children.iter().copied())
        .collect()
}

/// A change of surface `s`.
pub(crate) fn created(node: NodeId) -> NodeChange {
    NodeChange::Created {
        surface: "s".to_owned(),
        node,
    }
}

/// A destruction in surface `s`.
pub(crate) fn destroyed(node: NodeId) -> NodeChange {
    NodeChange::Destroyed {
        surface: "s".to_owned(),
        node,
    }
}

/// An update of surface `s` naming `props` and no other part.
pub(crate) fn updated(node: NodeId, props: &[&str]) -> NodeChange {
    NodeChange::Updated {
        surface: "s".to_owned(),
        node,
        props: props.iter().map(|name| (*name).to_owned()).collect(),
        metadata: false,
        accessibility: false,
        validation: false,
    }
}

/// A resolved view holding `props`, each a plain number.
pub(crate) fn view_with(props: &[(&str, i64)]) -> NodeView {
    NodeView {
        component_id: "c".to_owned(),
        instance_id: "c".to_owned(),
        kind: Some("Text".to_owned()),
        state: NodeState::Resolved,
        props: props
            .iter()
            .map(|(name, value)| ((*name).to_owned(), Prop::Plain(json!(value))))
            .collect(),
        metadata: None,
        accessibility: None,
        validation: None,
    }
}
