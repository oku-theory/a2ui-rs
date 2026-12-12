//! What the renderer keeps of a node, and the copy of a change set out of the processor.
//!
//! The copy runs while the processor is borrowed; what it returns is applied afterwards, so no
//! signal is set, and no effect runs, while the processor is held.

use std::collections::{HashMap, HashSet};

use a2ui_runtime::{
    Accessibility, MessageProcessor, Node, NodeChange, NodeId, NodeState, Prop, Validation,
};
use serde_json::Value;
use snafu::ensure;

use crate::error::{Error, MissingSnafu, UnsupportedSnafu};

/// The plain data a renderer reads of one node, copied out of the processor's [`Node`].
///
/// Props are looked up by name: an update puts an added prop last, so their order after an
/// update need not be the processor's.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NodeView {
    /// The id of the component the node resolves.
    pub(crate) component_id: String,
    /// The id of the node among the instances of that component.
    pub(crate) instance_id: String,
    /// The component's type; `None` for a pending node.
    pub(crate) kind: Option<String>,
    /// What the node stands for.
    pub(crate) state: NodeState,
    /// Its properties, by name.
    pub(crate) props: Vec<(String, Prop)>,
    /// The component's `metadata` key.
    pub(crate) metadata: Option<Value>,
    /// The component's resolved accessibility attributes.
    pub(crate) accessibility: Option<Accessibility>,
    /// The result of its checks.
    pub(crate) validation: Option<Validation>,
}

impl NodeView {
    /// The view of `node`.
    pub(crate) fn of(node: &Node) -> Self {
        Self {
            component_id: node.component_id.clone(),
            instance_id: node.instance_id.clone(),
            kind: node.kind.clone(),
            state: node.state,
            props: node.props.clone(),
            metadata: node.metadata.clone(),
            accessibility: node.accessibility.clone(),
            validation: node.validation.clone(),
        }
    }

    /// The property called `name`, if the view has it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the surface view (plan 6 T10) is the first reader"
        )
    )]
    pub(crate) fn prop(&self, name: &str) -> Option<&Prop> {
        self.props
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, prop)| prop)
    }

    /// Applies `patch`: the named props, and each part it carries.
    pub(crate) fn patch(&mut self, patch: ViewPatch) {
        for (name, prop) in patch.props {
            let held = self.props.iter().position(|(held, _)| *held == name);
            match (held, prop) {
                (Some(at), Some(prop)) => self.props[at].1 = prop,
                (None, Some(prop)) => self.props.push((name, prop)),
                (Some(at), None) => {
                    self.props.remove(at);
                }
                (None, None) => {}
            }
        }
        if let Some(metadata) = patch.metadata {
            self.metadata = metadata;
        }
        if let Some(accessibility) = patch.accessibility {
            self.accessibility = accessibility;
        }
        if let Some(validation) = patch.validation {
            self.validation = validation;
        }
    }
}

/// What an `Updated` change carries: the named props and the flagged parts, nothing else.
///
/// A node's kind and state never change under one id (the runtime replaces such a node), so
/// a patch does not carry them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ViewPatch {
    /// Each named prop: its new value, or `None` when the node no longer has it.
    pub(crate) props: Vec<(String, Option<Prop>)>,
    /// The new metadata, when it changed.
    pub(crate) metadata: Option<Option<Value>>,
    /// The new accessibility attributes, when they changed.
    pub(crate) accessibility: Option<Option<Accessibility>>,
    /// The new validation, when it changed.
    pub(crate) validation: Option<Option<Validation>>,
}

/// One node change, with the data it needs copied out of the processor.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ViewChange {
    /// A node came to exist.
    Created(NodeId, NodeView),
    /// A node that stays differs from what it was.
    Updated(NodeId, ViewPatch),
    /// A node ceased to exist.
    Destroyed(NodeId),
}

/// Copies `changes` out of `processor`, in order.
///
/// The processor holds each node as of the end of its batch, so a node created and destroyed
/// in the same set is absent: both changes are dropped, as is an update of a node a later
/// change destroys.
///
/// # Errors
///
/// [`ErrorKind::MissingNode`](crate::ErrorKind::MissingNode) when a created or updated node is
/// absent and no later change destroys it;
/// [`ErrorKind::UnsupportedChange`](crate::ErrorKind::UnsupportedChange) for a kind of change
/// this renderer does not know, never dropped silently.
pub(crate) fn copy_changes(
    processor: &MessageProcessor,
    changes: &[NodeChange],
) -> Result<Vec<ViewChange>, Error> {
    let destroyed_at: HashMap<NodeId, usize> = changes
        .iter()
        .enumerate()
        .filter_map(|(at, change)| match change {
            NodeChange::Destroyed { node, .. } => Some((*node, at)),
            _ => None,
        })
        .collect();
    let destroyed_later =
        |from: usize, id: NodeId| destroyed_at.get(&id).is_some_and(|at| *at >= from);
    let mut gone = HashSet::new();
    let mut views = Vec::with_capacity(changes.len());
    for (at, change) in changes.iter().enumerate() {
        match change {
            NodeChange::Created { surface, node } => match processor.node(surface, *node) {
                Some(held) => views.push(ViewChange::Created(*node, NodeView::of(held))),
                None => {
                    ensure!(
                        destroyed_later(at + 1, *node),
                        MissingSnafu { node: node.get() }
                    );
                    gone.insert(*node);
                }
            },
            NodeChange::Updated {
                surface,
                node,
                props,
                metadata,
                accessibility,
                validation,
                ..
            } => {
                let Some(held) = processor.node(surface, *node) else {
                    ensure!(
                        destroyed_later(at + 1, *node),
                        MissingSnafu { node: node.get() }
                    );
                    continue;
                };
                let patch = ViewPatch {
                    props: props
                        .iter()
                        .map(|name| (name.clone(), held.prop(name).cloned()))
                        .collect(),
                    metadata: metadata.then(|| held.metadata.clone()),
                    accessibility: accessibility.then(|| held.accessibility.clone()),
                    validation: validation.then(|| held.validation.clone()),
                };
                views.push(ViewChange::Updated(*node, patch));
            }
            NodeChange::Destroyed { node, .. } if gone.remove(node) => {}
            NodeChange::Destroyed { node, .. } => views.push(ViewChange::Destroyed(*node)),
            _ => return UnsupportedSnafu.fail().map_err(Error::from),
        }
    }
    Ok(views)
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
