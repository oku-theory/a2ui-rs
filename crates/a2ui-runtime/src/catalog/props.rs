//! Property kinds: what each position of a component's properties holds (Decision 121).
//!
//! A position is a `$ref` to a dynamic type (`DynamicString` and its siblings), `Action`,
//! `Checkable` (its `checks` list) or a child type. The walker slots use finds them, so the two
//! agree on `properties`, `items`, `prefixItems`, `allOf`, `anyOf`, `oneOf` and `$ref`s.
//!
//! A kind under a keyword the walk cannot follow is plain. A top-level property with any
//! classified position is listed only through those positions: its other nested fields are not
//! listed, and a position typed by several branches (`oneOf`) is listed once per branch kind, in
//! walk order. Every other top-level property is one `Plain` entry.

use std::collections::{BTreeMap, BTreeSet};

use super::compile::Bundle;
use super::entries::ComponentAttrs;
use super::shape::ComponentShape;
use super::walk::{Placed, SlotStep, Visitor, walk_all};
use crate::error::Error;

/// The dynamic type a binding position accepts, which decides how its value is coerced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum DynType {
    /// `DynamicString`.
    String,
    /// `DynamicNumber`.
    Number,
    /// `DynamicBoolean`.
    Boolean,
    /// `DynamicStringList`.
    StringList,
    /// `DynamicValue`.
    Value,
}

/// What a property position holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PropKind {
    /// A literal, a path or a function call of this dynamic type.
    Binding(DynType),
    /// One child component id.
    Child,
    /// A list of child ids, or a template.
    Children,
    /// An action: an agent event or a local function call.
    Action,
    /// The `checks` list of a `Checkable` component.
    Checks,
    /// Anything else, kept as authored.
    Plain,
}

/// One property position of a component, as a path from the component object.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PropSpec {
    /// The way from the component object to the position's value.
    pub(crate) steps: Vec<SlotStep>,
    /// What the position holds.
    pub(crate) kind: PropKind,
}

/// Properties of the envelope, which are never props: `accessibility` is read by the node
/// builder (resolved, in the node's scope) into `Node.accessibility`, the one source. A
/// catalog component that declares its own `accessibility` property keeps it validated by its
/// own schema, but the node still reads the key as the envelope's.
const ENVELOPE: [&str; 3] = ["id", "component", "accessibility"];

/// Finds the property positions of every kept component and records them on it.
///
/// # Errors
///
/// A `CatalogError` for a chain of more than `MAX_SCHEMA_DEPTH` `$ref`s (load rule 11's error)
/// and a walk past `MAX_ENTRY_EXPANSION` (one entry) or `MAX_CATALOG_EXPANSION` (all entries)
/// steps.
pub(super) fn attach(
    bundle: &Bundle,
    components: &mut BTreeMap<String, ComponentAttrs>,
) -> Result<(), Error> {
    let mut found = walk_all::<Props>(bundle, components)?;
    let root = bundle.document();
    for attrs in components.values_mut() {
        let mut props: Vec<PropSpec> = found
            .remove(attrs.name())
            .unwrap_or_default()
            .into_iter()
            .map(|placed| {
                let mut steps = placed.steps;
                // `Checkable` holds its list under `checks`; added once, after every re-rooting.
                if placed.leaf == PropKind::Checks {
                    steps.push(SlotStep::Key("checks".to_owned()));
                }
                PropSpec {
                    steps,
                    kind: placed.leaf,
                }
            })
            .collect();
        let named: BTreeSet<&str> = props
            .iter()
            .filter_map(|prop| match prop.steps.first() {
                Some(SlotStep::Key(name)) => Some(name.as_str()),
                _ => None,
            })
            .collect();
        let plain: Vec<PropSpec> = ComponentShape::of(&root, attrs.schema())
            .properties()
            .iter()
            .filter(|name| !ENVELOPE.contains(&name.as_str()) && !named.contains(name.as_str()))
            .map(|name| PropSpec {
                steps: vec![SlotStep::Key(name.clone())],
                kind: PropKind::Plain,
            })
            .collect();
        props.extend(plain);
        attrs.set_props(props);
    }
    Ok(())
}

/// The walk for property kinds.
struct Props;

impl Visitor for Props {
    type Leaf = PropKind;
    const REFUSES: Option<&'static str> = None;

    fn leaf(name: &str) -> Option<PropKind> {
        Some(match name {
            "DynamicString" => PropKind::Binding(DynType::String),
            "DynamicNumber" => PropKind::Binding(DynType::Number),
            "DynamicBoolean" => PropKind::Binding(DynType::Boolean),
            "DynamicStringList" => PropKind::Binding(DynType::StringList),
            "DynamicValue" => PropKind::Binding(DynType::Value),
            "Action" => PropKind::Action,
            "Checkable" => PropKind::Checks,
            "ComponentId" | "Child" => PropKind::Child,
            "ChildList" => PropKind::Children,
            _ => return None,
        })
    }

    /// One id under `items` is a list at the array.
    fn place(mut steps: Vec<SlotStep>, kind: PropKind) -> Placed<PropKind> {
        if kind == PropKind::Child && steps.last() == Some(&SlotStep::Items) {
            steps.pop();
            return Placed {
                steps,
                leaf: PropKind::Children,
            };
        }
        Placed { steps, leaf: kind }
    }
}

#[cfg(test)]
#[path = "props_tests.rs"]
mod tests;
