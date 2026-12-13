//! `expectViewTree`: the expected tree a step names, the tree read from the DOM, and their
//! comparison.

use a2ui_conformance::json_eq;
use serde_json::{Map, Value};

/// A node's render state, the DOM's `data-state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    Resolved,
    Pending,
    UnknownType,
    Cyclic,
}

impl NodeState {
    /// The state the YAML and `data-state` spell `text`.
    pub fn parse(text: &str) -> Result<Self, String> {
        match text {
            "resolved" => Ok(Self::Resolved),
            "pending" => Ok(Self::Pending),
            "unknown-type" => Ok(Self::UnknownType),
            "cyclic" => Ok(Self::Cyclic),
            other => Err(format!("unknown node state `{other}`")),
        }
    }
}

/// An `expectViewTree` node: an absent field is not checked.
///
/// `rendered` holds every other key: `text`, `value`, `url`, `name`, `axis`, `isValid`,
/// `validationErrors`, `validationResults`, `hints` and a custom component's props. The keys are
/// open, as a custom component's are, so a misspelled one fails as a value the DOM never renders.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewTree {
    pub id: String,
    pub kind: Option<String>,
    pub state: Option<NodeState>,
    pub occupies_layout: Option<bool>,
    pub rendered: Map<String, Value>,
    pub children: Option<Vec<ViewTree>>,
}

const STRUCTURAL: [&str; 5] = ["id", "type", "state", "occupiesLayout", "children"];

impl ViewTree {
    /// Reads an expected node at node address `at`; it needs a string `id`.
    pub fn parse(value: &Value, at: &str) -> Result<Self, String> {
        let Value::Object(fields) = value else {
            return Err(format!("{at}: a view tree node is a mapping"));
        };
        let text = |key: &str| match fields.get(key) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.clone())),
            Some(other) => Err(format!("{at}: `{key}` is {other}, not a string")),
        };
        let id = text("id")?.ok_or_else(|| format!("{at}: a view tree node needs an `id`"))?;
        let state = text("state")?.as_deref().map(NodeState::parse).transpose();
        let occupies_layout = match fields.get("occupiesLayout") {
            None => None,
            Some(Value::Bool(flag)) => Some(*flag),
            Some(other) => return Err(format!("{at}: `occupiesLayout` is {other}, not a bool")),
        };
        let children = match fields.get("children") {
            None => None,
            Some(Value::Array(items)) => Some(
                items
                    .iter()
                    .enumerate()
                    .map(|(index, item)| Self::parse(item, &format!("{at}/children/{index}")))
                    .collect::<Result<_, _>>()?,
            ),
            Some(other) => return Err(format!("{at}: `children` is {other}, not a list")),
        };
        Ok(Self {
            id,
            kind: text("type")?,
            state: state.map_err(|error| format!("{at}: {error}"))?,
            occupies_layout,
            rendered: fields
                .iter()
                .filter(|(key, _)| !STRUCTURAL.contains(&key.as_str()))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect(),
            children,
        })
    }
}

/// A node as the DOM shows it: its element's `data-node`, `data-component` and `data-state`,
/// whether it takes space, the values it renders, and its child nodes in order.
#[derive(Debug, Clone, PartialEq)]
pub struct DomNode {
    pub id: String,
    pub kind: Option<String>,
    pub state: NodeState,
    pub occupies_layout: bool,
    pub rendered: Map<String, Value>,
    pub children: Vec<DomNode>,
}

/// Every way `actual` differs from `expected`, each prefixed by its node address
/// (`root/children/0`); empty when they agree.
pub fn compare(expected: &ViewTree, actual: &DomNode) -> Vec<String> {
    let mut mismatches = Vec::new();
    compare_at(expected, actual, &expected.id, &mut mismatches);
    mismatches
}

fn compare_at(expected: &ViewTree, actual: &DomNode, at: &str, out: &mut Vec<String>) {
    if expected.id != actual.id {
        out.push(format!(
            "{at}: id is `{}`, expected `{}`",
            actual.id, expected.id
        ));
    }
    if let Some(kind) = &expected.kind
        && actual.kind.as_ref() != Some(kind)
    {
        out.push(format!(
            "{at}: type is {:?}, expected `{kind}`",
            actual.kind
        ));
    }
    if let Some(state) = expected.state
        && actual.state != state
    {
        out.push(format!(
            "{at}: state is {:?}, expected {state:?}",
            actual.state
        ));
    }
    if let Some(occupies) = expected.occupies_layout
        && actual.occupies_layout != occupies
    {
        out.push(format!(
            "{at}: occupiesLayout is {}, expected {occupies}",
            actual.occupies_layout
        ));
    }
    for (key, want) in &expected.rendered {
        match actual.rendered.get(key) {
            Some(have) if json_eq(have, want) => {}
            Some(have) => out.push(format!("{at}: `{key}` is {have}, expected {want}")),
            None => out.push(format!("{at}: `{key}` is not rendered, expected {want}")),
        }
    }
    let Some(children) = &expected.children else {
        return;
    };
    if children.len() != actual.children.len() {
        out.push(format!(
            "{at}: {} children, expected {}",
            actual.children.len(),
            children.len()
        ));
        return;
    }
    for (index, (want, have)) in children.iter().zip(&actual.children).enumerate() {
        compare_at(want, have, &format!("{at}/children/{index}"), out);
    }
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
#[path = "view_tree_tests.rs"]
mod view_tree_tests;
