//! What a refresh decided, held apart from the tree until it commits.

use std::collections::BTreeSet;

use super::{Node, NodeId};
use crate::pointer::Pointer;
use crate::processor::{NodeChange, Outcome};
use crate::rpc::CallKey;

/// What one node read while its props were resolved.
#[derive(Debug, Default)]
pub(crate) struct Reads {
    pub(crate) paths: Vec<Pointer>,
    /// The arrays whose length or replacement the node reads, not what their items hold.
    pub(crate) shapes: Vec<Pointer>,
    pub(crate) calls: Vec<CallKey>,
}

/// A node that stays and differs from what it was.
#[derive(Debug)]
pub(crate) struct Updated {
    pub(crate) node: NodeId,
    /// The props added, removed or changed, in the node's order, removed ones last, then
    /// `accessibility` when it changed and no prop of that name did.
    pub(crate) props: Vec<String>,
    pub(crate) metadata: bool,
    pub(crate) validation: bool,
}

impl Updated {
    /// How `after` differs from `before`, or `None` when it does not.
    ///
    /// Props are compared by name, so a reorder alone reports nothing. A node's state and data
    /// path are not compared: a node whose either changes is replaced, never refreshed.
    /// Metadata is compared as a whole: any difference sets the flag.
    pub(super) fn between(before: &Node, after: &Node) -> Option<Self> {
        let mut props: Vec<String> = after
            .props
            .iter()
            .filter(|(name, prop)| before.prop(name) != Some(prop))
            .map(|(name, _)| name.clone())
            .collect();
        props.extend(
            before
                .props
                .iter()
                .filter(|(name, _)| after.prop(name).is_none())
                .map(|(name, _)| name.clone()),
        );
        // Literals only: a rebound path or call is invisible here until Plan 6 T1.
        // Named like a prop, though it is not one: a component may or may not declare it.
        if before.accessibility != after.accessibility
            && !props.iter().any(|p| p == "accessibility")
        {
            props.push("accessibility".to_owned());
        }
        let metadata = before.metadata != after.metadata;
        let validation = before.validation != after.validation;
        (!props.is_empty() || metadata || validation).then_some(Self {
            node: after.id,
            props,
            metadata,
            validation,
        })
    }
}

/// The nodes a refresh makes, replaces and destroys, applied by [`NodeTree::commit`](super::NodeTree).
///
/// Computing it changes nothing: a refused message drops it, burning the ids it reserved.
#[derive(Debug, Default)]
pub(crate) struct Delta {
    /// The root node after the refresh.
    pub(crate) root: Option<NodeId>,
    /// The nodes to hold, made now or refreshed in place, with what each read.
    pub(crate) held: Vec<(Node, Reads)>,
    /// The ids of the nodes made, in the order they were made.
    pub(crate) created: Vec<NodeId>,
    /// The nodes to drop, subtrees included.
    pub(crate) destroyed: BTreeSet<NodeId>,
    /// The nodes refreshed in place that came out different, by node.
    pub(crate) updated: Vec<Updated>,
    /// The errors the refresh reports.
    pub(crate) outcome: Outcome,
}

impl Delta {
    /// The changes to queue for `surface`: nodes destroyed, then made, then updated.
    pub(crate) fn changes(&self, surface: &str) -> Vec<NodeChange> {
        let destroyed = self.destroyed.iter().map(|&node| NodeChange::Destroyed {
            surface: surface.to_owned(),
            node,
        });
        let created = self.created.iter().map(|&node| NodeChange::Created {
            surface: surface.to_owned(),
            node,
        });
        let updated = self.updated.iter().map(|update| NodeChange::Updated {
            surface: surface.to_owned(),
            node: update.node,
            props: update.props.clone(),
            metadata: update.metadata,
            validation: update.validation,
        });
        destroyed.chain(created).chain(updated).collect()
    }
}
