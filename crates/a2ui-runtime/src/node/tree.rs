//! The nodes of one surface and what each of them read.

use std::collections::{BTreeMap, BTreeSet};

use super::{Node, NodeId};
use crate::pointer::Pointer;
use crate::rpc::CallKey;
use crate::subscribe::Watchers;

/// The nodes of one surface, its root, and the paths and calls each node read.
#[derive(Debug, Default)]
pub(crate) struct NodeTree {
    root: Option<NodeId>,
    nodes: BTreeMap<NodeId, Node>,
    /// The data paths nodes read, to find the nodes a write touches.
    reads: Watchers<NodeId>,
    /// The nodes waiting on, or holding the answer of, each call to the agent.
    calls: BTreeMap<CallKey, BTreeSet<NodeId>>,
}

impl NodeTree {
    /// Holds `node`.
    pub(crate) fn insert(&mut self, node: Node) {
        self.nodes.insert(node.id, node);
    }

    /// Makes `root` the root node.
    pub(crate) fn set_root(&mut self, root: Option<NodeId>) {
        self.root = root;
    }

    /// The root node's id; `None` when the surface holds no `root` component.
    pub(crate) fn root(&self) -> Option<NodeId> {
        self.root
    }

    /// The node `id`, if the tree holds it.
    pub(crate) fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }

    /// The ids of every node the tree holds, in ascending id order, which is allocation order.
    pub(crate) fn ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes.keys().copied()
    }

    /// The nodes that asked for `call`.
    #[cfg(test)]
    pub(crate) fn waiting_on(&self, call: &CallKey) -> Vec<NodeId> {
        self.calls
            .get(call)
            .map_or_else(Vec::new, |nodes| nodes.iter().copied().collect())
    }

    /// Records the data paths `node` read and the calls it asked for.
    pub(crate) fn watch(&mut self, node: NodeId, reads: Vec<Pointer>, calls: Vec<CallKey>) {
        for path in reads {
            self.reads.watch(node, path);
        }
        for call in calls {
            self.calls.entry(call).or_default().insert(node);
        }
    }
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
