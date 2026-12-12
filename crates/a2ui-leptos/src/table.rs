//! The node table: one signal per node, and the application of copied changes to it.
//!
//! [`apply_changes`] holds the rules and is generic over a [`SignalStore`], so they are tested
//! with plain maps; [`NodeTable`] is the Leptos store, one `RwSignal` per node.

use std::cell::RefCell;
use std::collections::HashMap;

use a2ui_runtime::NodeId;
use leptos::prelude::{Dispose, GetUntracked, Owner, RwSignal};
use leptos::reactive::effect::batch;
use leptos::reactive::traits::Set;
use snafu::{OptionExt, ensure};

use crate::error::{DuplicateSnafu, Error, UnknownSnafu};
use crate::view::{NodeView, ViewChange};

/// Where the views of nodes live, by id.
pub(crate) trait SignalStore {
    /// The view of `node`, if the store holds it.
    fn get(&self, node: NodeId) -> Option<NodeView>;
    /// Adds `node` with `view`; the store does not hold it yet.
    fn insert(&mut self, node: NodeId, view: NodeView);
    /// Replaces the view of `node`; whether the store held it.
    fn set(&mut self, node: NodeId, view: NodeView) -> bool;
    /// Drops `node`; whether the store held it.
    fn remove(&mut self, node: NodeId) -> bool;
}

/// Applies `changes` to `store`, in order.
///
/// `Created` inserts a view, `Updated` patches only what it carries, `Destroyed` removes the
/// node, and nothing makes a removed node come back: the processor never reuses an id.
///
/// # Errors
///
/// [`ErrorKind::UnknownNode`](crate::ErrorKind::UnknownNode) for an update or a destruction of
/// a node the store does not hold, [`ErrorKind::DuplicateNode`](crate::ErrorKind::DuplicateNode)
/// for a creation of one it holds. The changes before the failing one stay applied.
pub(crate) fn apply_changes(
    changes: Vec<ViewChange>,
    store: &mut impl SignalStore,
) -> Result<(), Error> {
    for change in changes {
        match change {
            ViewChange::Created(node, view) => {
                ensure!(
                    store.get(node).is_none(),
                    DuplicateSnafu { node: node.get() }
                );
                store.insert(node, view);
            }
            ViewChange::Updated(node, patch) => {
                let mut view = store.get(node).context(UnknownSnafu { node: node.get() })?;
                view.patch(patch);
                ensure!(store.set(node, view), UnknownSnafu { node: node.get() });
            }
            ViewChange::Destroyed(node) => {
                ensure!(store.remove(node), UnknownSnafu { node: node.get() });
            }
        }
    }
    Ok(())
}

/// The views of the nodes of every surface of a host, one signal per node.
///
/// Its signals belong to the owner it was made with, whatever owner is current when a change
/// is applied (an effect, a callback), so they live until a node is destroyed or that owner
/// is. A removed node's signal is disposed at once: a reader holding it gets `None` from
/// `try_get`.
#[derive(Debug)]
pub(crate) struct NodeTable {
    owner: Owner,
    signals: HashMap<NodeId, RwSignal<NodeView>>,
}

impl NodeTable {
    /// An empty table whose signals belong to `owner`.
    pub(crate) fn new(owner: Owner) -> Self {
        Self {
            owner,
            signals: HashMap::new(),
        }
    }

    /// Applies `changes` to `table` in one batch: an immediate effect reading several of the
    /// nodes runs once, after the last change.
    ///
    /// The table is borrowed only while the changes apply, not while the batch's effects run.
    ///
    /// # Errors
    ///
    /// As [`apply_changes`].
    pub(crate) fn apply(table: &RefCell<Self>, changes: Vec<ViewChange>) -> Result<(), Error> {
        batch(|| apply_changes(changes, &mut *table.borrow_mut()))
    }

    /// The signal of `node`, if the table holds it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the surface view (plan 6 T10) is the first reader"
        )
    )]
    pub(crate) fn signal(&self, node: NodeId) -> Option<RwSignal<NodeView>> {
        self.signals.get(&node).copied()
    }

    /// How many nodes the table holds.
    pub(crate) fn len(&self) -> usize {
        self.signals.len()
    }
}

impl SignalStore for NodeTable {
    fn get(&self, node: NodeId) -> Option<NodeView> {
        self.signals.get(&node)?.try_get_untracked()
    }

    fn insert(&mut self, node: NodeId, view: NodeView) {
        let signal = self.owner.with(|| RwSignal::new(view));
        self.signals.insert(node, signal);
    }

    fn set(&mut self, node: NodeId, view: NodeView) -> bool {
        self.signals
            .get(&node)
            .is_some_and(|signal| signal.try_set(view).is_none())
    }

    fn remove(&mut self, node: NodeId) -> bool {
        self.signals.remove(&node).map(Dispose::dispose).is_some()
    }
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
