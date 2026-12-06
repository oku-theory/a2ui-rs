//! Refreshes a tree against the definitions and data a message would leave.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::delta::{Delta, Updated};
use super::resolve::{Builder, Inputs, Matching};
use super::{Node, NodeId, NodeIds, NodeState, NodeTree};
use crate::error::Error;
use crate::pointer::Pointer;
use crate::processor::{Resolved, ScopeSpec, state_limit};

/// What a message touched, to find the nodes to resolve again.
#[derive(Default)]
pub(crate) struct Touched<'a> {
    /// The components the message sent or removed: their nodes and those nodes' parents.
    pub(crate) components: Vec<&'a str>,
    /// The nodes whose data changed.
    pub(crate) nodes: Vec<NodeId>,
}

/// What `base` becomes under `inputs`, without changing it.
///
/// A node keeps its id while its component id, type, data path and place among its siblings
/// hold; a child whose component arrived, went or changed type is made again and its parent
/// refreshed. With an empty `base` this builds the tree. The nodes of the components and data
/// `touched` are resolved again, the rest of the tree is not read.
///
/// # Errors
///
/// A state limit error when the tree would hold more than `inputs.max_nodes` nodes.
pub(crate) fn refresh<E>(
    base: &NodeTree,
    inputs: &Inputs<'_>,
    ids: &mut NodeIds,
    touched: &Touched<'_>,
    eval: E,
) -> Result<Delta, Error>
where
    E: FnMut(&Value, ScopeSpec) -> Resolved,
{
    let mut builder = Builder {
        inputs,
        ids,
        eval,
        base,
        made: 0,
        reported: BTreeSet::new(),
        delta: Delta::default(),
        matching: Matching::default(),
    };
    builder.settle_root()?;
    let mut dirty: BTreeSet<NodeId> = touched.nodes.iter().copied().collect();
    for component in &touched.components {
        for node in base.of_component(component) {
            dirty.insert(node);
            dirty.extend(base.parent(node));
        }
    }
    // A parent's id is lower than its children's (`NodeTree::commit` asserts it), so each node
    // is read after the nodes that may replace it.
    for node in dirty {
        builder.refresh_node(node)?;
    }
    let max = inputs.max_nodes;
    if base.len() - builder.delta.destroyed.len() + builder.delta.created.len() > max {
        return Err(state_limit("Node", max));
    }
    Ok(builder.delta)
}

impl<E> Builder<'_, E>
where
    E: FnMut(&Value, ScopeSpec) -> Resolved,
{
    /// Keeps, replaces or makes the root node.
    fn settle_root(&mut self) -> Result<(), Error> {
        let wanted = self.inputs.components.component("root").is_some();
        if let Some(old) = self.base.root() {
            if wanted && self.reusable(old) {
                self.delta.root = Some(old);
                return Ok(());
            }
            self.destroy(old);
        }
        self.delta.root = if wanted {
            Some(self.expand("root", &Pointer::root(), &[])?)
        } else {
            None
        };
        Ok(())
    }

    /// Reads node `id` again in place; one that must be replaced is left to its parent.
    ///
    /// A node returned by `NodeTree::notified` is always resolved and of its component's type,
    /// so only a component the message sent can need replacing, and that marks the parent.
    /// A node of unknown type is read again too, for its metadata; a pending one is replaced.
    fn refresh_node(&mut self, id: NodeId) -> Result<(), Error> {
        let inputs = self.inputs;
        let Some(old) = self.base.node(id) else {
            return Ok(());
        };
        if self.delta.destroyed.contains(&id) || old.state == NodeState::Pending {
            return Ok(());
        }
        let Some(component) = inputs
            .components
            .component(&old.component_id)
            .filter(|component| same_kind(old, component))
        else {
            return Ok(());
        };
        let mut node = old.clone();
        self.matching = self.matching_children(old);
        let reads = self.fill(&mut node, component)?;
        let leftover = std::mem::take(&mut self.matching).pool;
        for child in leftover.into_values() {
            self.destroy(child);
        }
        if let Some(update) = Updated::between(old, &node) {
            self.delta.updated.push(update);
        }
        self.delta.held.push((node, reads));
        Ok(())
    }

    /// The old children of `node`, by what a new child must share with one to be it.
    ///
    /// The pool keys on the old child's own data path and flattens every child prop, so one
    /// component id under two props shares an occurrence counter; [`Builder::child`] looks up
    /// by the path the new child would have, a template item's own.
    fn matching_children(&self, node: &Node) -> Matching {
        let mut matching = Matching::default();
        let mut counts: BTreeMap<(String, Pointer), usize> = BTreeMap::new();
        for child in node.children() {
            let Some(held) = self.base.node(child) else {
                continue;
            };
            let slot = (held.component_id.clone(), held.data_path.clone());
            let seen = counts.entry(slot.clone()).or_insert(0);
            matching.pool.insert((slot.0, slot.1, *seen), child);
            *seen += 1;
        }
        matching
    }

    /// The node for child component `id` at data path `at`, inside the template items `items`:
    /// an old child when one fits.
    pub(super) fn child(
        &mut self,
        id: &str,
        at: &Pointer,
        items: &[usize],
    ) -> Result<NodeId, Error> {
        let seen = self
            .matching
            .seen
            .entry((id.to_owned(), at.clone()))
            .or_insert(0);
        let occurrence = *seen;
        *seen += 1;
        if let Some(old) = self
            .matching
            .pool
            .remove(&(id.to_owned(), at.clone(), occurrence))
        {
            if self.reusable(old) {
                return Ok(old);
            }
            self.destroy(old);
        }
        self.expand(id, at, items)
    }

    /// Whether node `old` still stands for what its component is: present, or absent as a
    /// pending node was, and of the type it was made for.
    fn reusable(&self, old: NodeId) -> bool {
        let Some(node) = self.base.node(old) else {
            return false;
        };
        match self.inputs.components.component(&node.component_id) {
            None => node.state == NodeState::Pending,
            Some(component) => node.state != NodeState::Pending && same_kind(node, component),
        }
    }

    /// Destroys `node` and every node beneath it.
    fn destroy(&mut self, node: NodeId) {
        self.delta.destroyed.extend(self.base.subtree(node));
    }
}

/// Whether `component` has the type `node` was made for.
fn same_kind(node: &Node, component: &Map<String, Value>) -> bool {
    node.kind.as_deref() == component.get("component").and_then(Value::as_str)
}
