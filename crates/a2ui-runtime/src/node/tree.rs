//! The nodes of one surface and what each of them read.

use std::collections::{BTreeMap, BTreeSet};

use super::delta::{Delta, Reads};
use super::{Node, NodeId};
use crate::data::{DataModel, Write};
use crate::rpc::CallKey;
use crate::subscribe::Watchers;

/// The nodes of one surface, its root, and the paths and calls each node read.
#[derive(Debug, Default)]
pub(crate) struct NodeTree {
    root: Option<NodeId>,
    nodes: BTreeMap<NodeId, Node>,
    /// The node listing each node as a child; the root has none.
    parents: BTreeMap<NodeId, NodeId>,
    /// The nodes of each component id.
    by_component: BTreeMap<String, BTreeSet<NodeId>>,
    /// The data paths nodes read, to find the nodes a write touches.
    reads: Watchers<NodeId>,
    /// The arrays nodes read the shape of: a template's node reads its array's length.
    shapes: Watchers<NodeId>,
    /// The nodes waiting on, or holding the answer of, each call to the agent.
    calls: BTreeMap<CallKey, BTreeSet<NodeId>>,
    /// The calls each node asked for, to drop them when the node is refreshed.
    asked: BTreeMap<NodeId, Vec<CallKey>>,
}

impl NodeTree {
    /// The root node's id; `None` when the surface holds no `root` component.
    pub(crate) fn root(&self) -> Option<NodeId> {
        self.root
    }

    /// The node `id`, if the tree holds it.
    pub(crate) fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// How many nodes the tree holds.
    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    /// The ids of every node the tree holds, in ascending id order, which is allocation order.
    pub(crate) fn ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes.keys().copied()
    }

    /// The node that lists `id` as a child.
    pub(crate) fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.parents.get(&id).copied()
    }

    /// The nodes that stand for component `id`, in ascending id order.
    pub(crate) fn of_component(&self, id: &str) -> impl Iterator<Item = NodeId> + '_ {
        self.by_component.get(id).into_iter().flatten().copied()
    }

    /// `root` and every node beneath it, in depth-first order.
    pub(crate) fn subtree(&self, root: NodeId) -> Vec<NodeId> {
        let mut found = Vec::new();
        let mut pending = vec![root];
        while let Some(id) = pending.pop() {
            found.push(id);
            if let Some(node) = self.nodes.get(&id) {
                pending.extend(node.children().into_iter().rev());
            }
        }
        found
    }

    /// The nodes that read a path `write` changed, in registration order.
    pub(crate) fn notified(&self, write: &Write, model: &DataModel) -> Vec<NodeId> {
        let mut found = self.reads.notified(write, model);
        found.extend(
            self.shapes
                .notified_where(write, |array| write.changes_shape(array, model)),
        );
        found
    }

    /// How many paths and array shapes the nodes read.
    ///
    /// One per read: a path two fields of a node read counts twice.
    pub(crate) fn watcher_count(&self) -> usize {
        self.reads.count() + self.shapes.count()
    }

    /// The nodes that asked for `call`.
    pub(crate) fn waiting_on(&self, call: &CallKey) -> Vec<NodeId> {
        self.calls
            .get(call)
            .map_or_else(Vec::new, |nodes| nodes.iter().copied().collect())
    }

    /// Applies `delta`: drops the nodes it destroys, holds the ones it made or refreshed.
    pub(crate) fn commit(&mut self, delta: Delta) {
        for &id in &delta.destroyed {
            if let Some(node) = self.nodes.remove(&id) {
                self.forget_component(&node);
            }
            self.parents.remove(&id);
            self.forget_reads(id);
        }
        for (node, reads) in delta.held {
            let id = node.id;
            debug_assert!(
                !delta.destroyed.contains(&id),
                "a node is both held and destroyed"
            );
            debug_assert!(
                node.children().into_iter().all(|child| child > id),
                "a child's id is greater than its parent's, which the refresh order relies on"
            );
            self.forget_reads(id);
            for child in node.children() {
                self.parents.insert(child, id);
            }
            self.by_component
                .entry(node.component_id.clone())
                .or_default()
                .insert(id);
            self.nodes.insert(id, node);
            self.watch(id, reads);
        }
        self.root = delta.root;
    }

    /// Records the data paths `node` read and the calls it asked for.
    fn watch(&mut self, node: NodeId, reads: Reads) {
        for path in reads.paths {
            self.reads.watch(node, path);
        }
        for array in reads.shapes {
            self.shapes.watch(node, array);
        }
        for call in &reads.calls {
            self.calls.entry(call.clone()).or_default().insert(node);
        }
        if !reads.calls.is_empty() {
            self.asked.insert(node, reads.calls);
        }
    }

    /// Drops what `node` read, which it is about to read again or is gone.
    fn forget_reads(&mut self, node: NodeId) {
        self.reads.unwatch(&node);
        self.shapes.unwatch(&node);
        for call in self.asked.remove(&node).into_iter().flatten() {
            if let Some(waiting) = self.calls.get_mut(&call) {
                waiting.remove(&node);
                if waiting.is_empty() {
                    self.calls.remove(&call);
                }
            }
        }
    }

    /// Takes a destroyed `node` out of the index by component id.
    fn forget_component(&mut self, node: &Node) {
        if let Some(held) = self.by_component.get_mut(&node.component_id) {
            held.remove(&node.id);
            if held.is_empty() {
                self.by_component.remove(&node.component_id);
            }
        }
    }
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
