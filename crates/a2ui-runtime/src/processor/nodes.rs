//! Resolves a surface into its tree of nodes, and refreshes the tree when a message changes it.

use super::reactive::{Evaluating, Pass};
use super::{MessageProcessor, Outcome};
use crate::error::{Error, ProcessFailure};
use crate::evaluate::AgentRequest;
use crate::node::{self, Delta, Inputs, NodeTree, Touched};
use crate::rpc::CallKey;
use crate::surface::{Staged, Surface};

/// The surface a tree is refreshed for.
pub(super) enum Source<'a> {
    /// A surface the processor holds.
    Stored(&'a str),
    /// A surface a `createSurface` is about to store.
    New(&'a Surface),
}

/// A refresh worked out and not applied: the new state of the tree and the calls it wants.
pub(super) struct Prepared {
    delta: Delta,
    wanted: Vec<(CallKey, AgentRequest)>,
}

impl MessageProcessor {
    /// The refresh of `source`'s tree if `staged` were stored, with `touched` read again.
    ///
    /// On [`Pass::Again`] a cached failure stays the answer; on [`Pass::First`] its call is wanted
    /// anew.
    ///
    /// Nothing changes, the calls the bindings ask for included: [`MessageProcessor::commit_nodes`]
    /// applies the result, so a message refused later sends nothing and the tree stays as it was.
    pub(super) fn prepare_nodes(
        &mut self,
        source: Source<'_>,
        staged: Option<&Staged>,
        touched: &Touched<'_>,
        pass: Pass,
    ) -> Result<Prepared, Error> {
        let surface = match source {
            Source::Stored(id) => self.surfaces.get(id).ok_or_else(|| {
                Error::from(ProcessFailure::SurfaceNotFound { id: id.into() }).with_surface(id)
            })?,
            Source::New(surface) => surface,
        };
        let view = staged.map(|staged| surface.view(staged));
        let inputs = Inputs {
            surface,
            components: match &view {
                Some(view) => view,
                None => surface,
            },
            catalogs: &self.catalogs,
            max_nodes: self.state_limits.max_nodes(),
        };
        let empty = NodeTree::default();
        let base = self.trees.get(surface.id()).unwrap_or(&empty);
        let functions = &self.functions;
        let mut recorder = self.calls.recorder(surface.id());
        if pass == Pass::Again {
            recorder = recorder.keeping_failures();
        }
        let delta = node::refresh(base, &inputs, &mut self.node_ids, touched, |value, spec| {
            Evaluating {
                catalogs: inputs.catalogs,
                functions,
            }
            .evaluate(surface, value, spec, &mut recorder)
        })?;
        Ok(Prepared {
            delta,
            wanted: recorder.into_wanted(),
        })
    }

    /// Applies `prepared` to the tree of surface `surface_id`: queues its changes and sends the
    /// calls it wants. The outcome holds the messages sent and the errors to report.
    pub(super) fn commit_nodes(&mut self, surface_id: &str, prepared: Prepared) -> Outcome {
        let Prepared { mut delta, wanted } = prepared;
        self.changes.nodes.extend(delta.changes(surface_id));
        let mut outcome = std::mem::take(&mut delta.outcome);
        self.trees
            .entry(surface_id.to_owned())
            .or_default()
            .commit(delta);
        self.calls.at(self.clock.now_ms());
        self.calls.send(surface_id, wanted, &mut outcome.outbound);
        outcome
    }
}

#[cfg(test)]
#[path = "nodes_tests.rs"]
mod tests;
