//! Child slots: where a component schema holds the ids of its children (Decision 70).
//!
//! A slot is a `$ref` to the common type `ComponentId` or `Child` (one id) or `ChildList`
//! (a list of ids, or a template whose `componentId` is the child). The walk follows
//! `properties`, `items`, `prefixItems`, `allOf`, `anyOf`, `oneOf` and `$ref`s, iteratively and
//! within `MAX_ENTRY_EXPANSION` and `MAX_SCHEMA_DEPTH` `$ref` hops; no other string is ever
//! read as a child id.

use std::collections::BTreeMap;

use super::compile::Bundle;
use super::entries::ComponentAttrs;
pub(crate) use super::walk::SlotStep;
use super::walk::{Placed, Visitor, walk_all};
use crate::error::Error;

/// One place a component holds child ids, as a path from the component object.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ChildSlot {
    /// The way from the component object to the slot's value.
    pub(crate) steps: Vec<SlotStep>,
    /// Whether the value is one id or a list of them.
    pub(crate) kind: SlotKind,
}

/// What a slot's value holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SlotKind {
    /// One component id.
    Single,
    /// An array of ids, or a template object whose `componentId` is the child.
    List,
}

/// Finds the child slots of every kept component and records them on it.
///
/// # Errors
///
/// A `CatalogError` for a slot under an unsupported keyword, a slot inside a recursive
/// definition, a chain of more than `MAX_SCHEMA_DEPTH` `$ref`s (load rule 11's error), and a
/// walk past `MAX_ENTRY_EXPANSION` (one entry) or `MAX_CATALOG_EXPANSION` (all entries) steps.
pub(super) fn attach(
    bundle: &Bundle,
    components: &mut BTreeMap<String, ComponentAttrs>,
) -> Result<(), Error> {
    let mut found = walk_all::<Slots>(bundle, components)?;
    for attrs in components.values_mut() {
        let slots = found.remove(attrs.name()).unwrap_or_default();
        attrs.set_child_slots(
            slots
                .into_iter()
                .map(|placed| ChildSlot {
                    steps: placed.steps,
                    kind: placed.leaf,
                })
                .collect(),
        );
    }
    Ok(())
}

/// The walk for child ids: a `$ref` to `ComponentId`, `Child` or `ChildList`.
struct Slots;

impl Visitor for Slots {
    type Leaf = SlotKind;
    const REFUSES: Option<&'static str> = Some("child slot");

    fn leaf(name: &str) -> Option<SlotKind> {
        match name {
            "ComponentId" | "Child" => Some(SlotKind::Single),
            "ChildList" => Some(SlotKind::List),
            _ => None,
        }
    }

    /// One id under `items` is a list of ids at the array.
    fn place(mut steps: Vec<SlotStep>, kind: SlotKind) -> Placed<SlotKind> {
        if kind == SlotKind::Single && steps.last() == Some(&SlotStep::Items) {
            steps.pop();
            return Placed {
                steps,
                leaf: SlotKind::List,
            };
        }
        Placed { steps, leaf: kind }
    }
}

#[cfg(test)]
#[path = "slots_tests.rs"]
mod tests;
