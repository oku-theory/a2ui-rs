//! The resolved view of a surface a `validate` case expects: its tree of nodes as JSON.

use std::collections::BTreeMap;

use a2ui_runtime::{MessageProcessor, Node, NodeId, NodeState, Prop, Severity};
use serde_json::{Map, Value, json};

use crate::compare::{json_covers, json_eq};

/// The nodes of surface `surface` that hold a component, from its root down.
///
/// A pending node holds none. A processor that resolves no nodes, or a surface without a root,
/// gives none.
pub fn reachable<'a>(processor: &'a MessageProcessor, surface: &str) -> Vec<&'a Node> {
    let mut found = Vec::new();
    let mut pending: Vec<NodeId> = processor.root(surface).into_iter().collect();
    while let Some(id) = pending.pop() {
        let Some(node) = processor.node(surface, id) else {
            continue;
        };
        for (_, prop) in &node.props {
            children(prop, &mut pending);
        }
        if node.state != NodeState::Pending {
            found.push(node);
        }
    }
    found
}

/// The nodes of surface `surface`, by instance id, each as `{id, component, ...props}`.
///
/// A node's props are its resolved values: a binding reads as its value, a child as its instance
/// id, a list of children as their instance ids.
pub fn components(processor: &MessageProcessor, surface: &str) -> BTreeMap<String, Value> {
    reachable(processor, surface)
        .into_iter()
        .map(|node| (node.instance_id.clone(), render(processor, surface, node)))
        .collect()
}

/// The keys under which a component names its children, in every catalog the cases use.
const CHILD_KEYS: [&str; 6] = [
    "child",
    "children",
    "componentId",
    "trigger",
    "content",
    "entryPoint",
];

/// The components `processor` holds for `surface` that `root` reaches through its raw child ids,
/// yet no node resolves.
///
/// A template's `componentId` is never followed, empty or not: an empty list expands it to no
/// node, and what lies below it with it; a non-empty one is left unchecked here. An orphan, which `root` does not reach, is not listed. A processor that
/// resolves no nodes lists none.
pub fn dropped(
    processor: &MessageProcessor,
    surface: &str,
    nodes: &BTreeMap<String, Value>,
) -> Vec<String> {
    let (Some(held), Some(_)) = (processor.surface(surface), processor.root(surface)) else {
        return Vec::new();
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut pending = vec!["root".to_owned()];
    let mut lost = Vec::new();
    while let Some(id) = pending.pop() {
        let Some(component) = held.component(&id) else {
            continue;
        };
        if !seen.insert(id.clone()) {
            continue;
        }
        if !nodes.contains_key(&id) {
            lost.push(id);
            continue;
        }
        for (key, value) in component {
            named(CHILD_KEYS.contains(&key.as_str()), value, &mut pending);
        }
    }
    lost
}

/// The ids `value` names as children, pushed on `into`: the strings under a child key.
fn named(slot: bool, value: &Value, into: &mut Vec<String>) {
    match value {
        Value::String(id) if slot => into.push(id.clone()),
        Value::Array(items) => items.iter().for_each(|item| named(slot, item, into)),
        Value::Object(fields) if fields.contains_key("path") => {}
        Value::Object(fields) => fields
            .iter()
            .for_each(|(key, item)| named(CHILD_KEYS.contains(&key.as_str()), item, into)),
        _ => {}
    }
}

/// Each node id `prop` holds, pushed on `into`.
fn children(prop: &Prop, into: &mut Vec<NodeId>) {
    match prop {
        Prop::Node(id) => into.push(*id),
        Prop::Nodes(ids) => into.extend(ids),
        Prop::List(items) => items.iter().for_each(|item| children(item, into)),
        Prop::Object(fields) => fields.iter().for_each(|(_, item)| children(item, into)),
        Prop::Plain(_) | Prop::Binding { .. } | Prop::Action(_) => {}
    }
}

fn render(processor: &MessageProcessor, surface: &str, node: &Node) -> Value {
    let mut map = Map::new();
    for (name, prop) in &node.props {
        map.insert(name.clone(), value(processor, surface, prop));
    }
    // After the props, so a prop called `id` cannot replace the node's own.
    map.insert("id".to_owned(), json!(node.instance_id));
    if let Some(kind) = &node.kind {
        map.insert("component".to_owned(), json!(kind));
    }
    Value::Object(map)
}

fn value(processor: &MessageProcessor, surface: &str, prop: &Prop) -> Value {
    let instance = |id: &NodeId| {
        processor
            .node(surface, *id)
            .map_or(Value::Null, |node| json!(node.instance_id))
    };
    match prop {
        Prop::Plain(value) | Prop::Action(value) | Prop::Binding { value, .. } => value.clone(),
        Prop::Node(id) => instance(id),
        Prop::Nodes(ids) => Value::Array(ids.iter().map(instance).collect()),
        Prop::List(items) => Value::Array(
            items
                .iter()
                .map(|item| value(processor, surface, item))
                .collect(),
        ),
        Prop::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(name, item)| (name.clone(), value(processor, surface, item)))
                .collect(),
        ),
    }
}

/// What the node `component` among `nodes` says of its checks, under the key `key`.
///
/// `isValid`, `validationErrors`, `validationResults` and `validationResult`; a node with no
/// checks is valid and holds none. `None` for any other key or a component with no node.
pub fn validation(nodes: &[&Node], component: &str, key: &str) -> Option<Value> {
    let node = nodes.iter().find(|node| node.instance_id == component)?;
    let held = node.validation.as_ref();
    let result = |result: &a2ui_runtime::CheckResult| {
        let severity = match result.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
            _ => return Value::Null,
        };
        let mut shown = Map::new();
        shown.insert("valid".to_owned(), json!(result.valid));
        if let Some(code) = &result.code {
            shown.insert("code".to_owned(), json!(code));
        }
        if let Some(message) = &result.message {
            shown.insert("message".to_owned(), json!(message));
        }
        shown.insert("severity".to_owned(), json!(severity));
        Value::Object(shown)
    };
    Some(match key {
        "isValid" => json!(held.is_none_or(|held| held.is_valid)),
        "validationErrors" => json!(held.map_or_else(Vec::new, |held| held.errors.clone())),
        "validationResults" => Value::Array(
            held.map(|held| held.results.iter().map(result).collect())
                .unwrap_or_default(),
        ),
        "validationResult" => held
            .and_then(|held| held.result.as_ref())
            .map_or(Value::Null, result),
        _ => return None,
    })
}

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod tests;

/// Whether `have`, a node's `key` from [`validation`], is what the case `want`s.
///
/// `validationResult` is the first failed check: `validation_result.yaml` omits `severity` there
/// where it lists it in `validationResults`, so a case names only the fields it checks.
pub fn validation_matches(key: &str, have: &Value, want: &Value) -> bool {
    if key == "validationResult" {
        json_covers(have, want)
    } else {
        json_eq(have, want)
    }
}
