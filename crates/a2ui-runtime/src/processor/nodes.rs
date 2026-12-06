//! Resolves a surface into its tree of nodes.

use super::MessageProcessor;
use super::reactive::Evaluating;
use crate::error::Error;
use crate::node::{self, Built, Inputs};
use crate::surface::Surface;

impl MessageProcessor {
    /// The tree of `surface`, which the processor does not hold yet.
    ///
    /// Calls the bindings ask for are registered as the tree is built; when it fails, the surface
    /// never exists, so they are forgotten and their messages dropped with the error.
    pub(super) fn build_tree(&mut self, surface: &Surface) -> Result<Built, Error> {
        let inputs = Inputs {
            surface,
            catalogs: &self.catalogs,
            max_nodes: self.state_limits.max_nodes(),
        };
        let now_ms = self.clock.now_ms();
        let functions = &self.functions;
        let calls = &mut self.calls;
        let built = node::build(&inputs, &mut self.node_ids, |value, spec, pass| {
            Evaluating {
                catalogs: inputs.catalogs,
                functions,
                calls: &mut *calls,
                now_ms,
            }
            .evaluate(surface, value, spec, pass)
        });
        if built.is_err() {
            self.calls.forget_surface(surface.id());
        }
        built
    }
}

#[cfg(test)]
#[path = "nodes_tests.rs"]
mod tests;
