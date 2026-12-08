//! What a processor changed since the host last looked: nodes made and destroyed, data written.

use super::{MessageProcessor, Outcome};
use crate::node::{NodeId, NodeTree};
use crate::pointer::Pointer;

/// What changed on the surfaces of a processor, in the order it happened.
///
/// A processor queues every change; the `Outcome` of a `handle`, `write` or `invoke` that succeeds
/// drains the queue into [`Outcome::changes`] (`dispatch_action` and `gesture` leave it queued),
/// and [`MessageProcessor::take_changes`] drains it at any time. A call that fails leaves the
/// queue for the next one, so a failed batch loses nothing its earlier messages did.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangeSet {
    /// The nodes made, destroyed and updated, in order.
    pub nodes: Vec<NodeChange>,
    /// The data paths `updateDataModel` and [`MessageProcessor::write`] wrote, each with the id of
    /// its surface, in order, unless the write changed nothing. Writes made by actions are not
    /// reported, though the nodes that read them are: expect a node update without its path.
    pub paths: Vec<(String, Pointer)>,
    /// The surfaces a `createSurface` made, in order.
    pub created_surfaces: Vec<String>,
    /// The surfaces a `deleteSurface` removed, in order.
    pub deleted_surfaces: Vec<String>,
}

impl ChangeSet {
    /// Appends everything `other` holds after what this set holds, in order.
    pub fn merge(&mut self, other: ChangeSet) {
        self.nodes.extend(other.nodes);
        self.paths.extend(other.paths);
        self.created_surfaces.extend(other.created_surfaces);
        self.deleted_surfaces.extend(other.deleted_surfaces);
    }

    /// Records every node of `tree`, a tree of `surface` that is dropped, as destroyed.
    fn destroyed(&mut self, surface: &str, tree: &NodeTree) {
        self.nodes
            .extend(tree.ids().map(|node| NodeChange::Destroyed {
                surface: surface.to_owned(),
                node,
            }));
    }
}

/// One node made, destroyed or changed.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum NodeChange {
    /// A node came to exist.
    Created {
        /// The surface of the node.
        surface: String,
        /// The node.
        node: NodeId,
    },
    /// A node ceased to exist; its id is never reused.
    Destroyed {
        /// The surface of the node.
        surface: String,
        /// The node.
        node: NodeId,
    },
    /// A node that stays differs from what it was.
    ///
    /// Each refresh reports a node once, and not when it created the node.
    Updated {
        /// The surface of the node.
        surface: String,
        /// The node.
        node: NodeId,
        /// The names of the props added, removed or changed. Only prop names: the node's
        /// accessibility attributes are never named here, whatever the catalog declares.
        props: Vec<String>,
        /// Whether the node's metadata changed.
        metadata: bool,
        /// Whether the node's resolved accessibility attributes changed, because the component
        /// or something its `label`, `description` or `hidden` reads did.
        accessibility: bool,
        /// Whether the result of the node's checks changed.
        validation: bool,
    },
}

impl MessageProcessor {
    /// Drains and returns the changes queued since the last call that returned them.
    pub fn take_changes(&mut self) -> ChangeSet {
        std::mem::take(&mut self.changes)
    }

    /// Destroys the tree of surface `surface`; the surface and its data model stay.
    ///
    /// The surface resolves no tree again: a later message still updates its components and data
    /// but builds no node and sends no call for them, until `deleteSurface` removes it.
    ///
    /// Each node is destroyed once: a surface with no tree, or one already disposed, changes
    /// nothing. The outcome holds every change queued so far, not only this surface's
    /// `Destroyed` entries: it also delivers what an earlier failed batch left queued and carried. Pending
    /// calls of the surface are not cancelled; that stays with the caller.
    pub fn dispose_surface(&mut self, surface: &str) -> Outcome {
        self.drop_tree(surface);
        self.disposed.insert(surface.to_owned());
        let outcome = Outcome {
            changes: self.take_changes(),
            ..Outcome::default()
        };
        self.carried(outcome)
    }

    /// Drops the tree of `surface`, if it has one, and queues the destruction of its nodes.
    pub(super) fn drop_tree(&mut self, surface: &str) {
        if let Some(tree) = self.trees.remove(surface) {
            self.changes.destroyed(surface, &tree);
        }
    }
}

#[cfg(test)]
#[path = "changes_tests.rs"]
mod tests;
