//! Evaluates a binding the way a node does: calls to the agent are shared and their answers kept.

use serde_json::Value;

use super::{MessageProcessor, Outcome};
use crate::error::{Error, ProcessFailure};
use crate::evaluate::{Evaluator, Scope};

/// Whether an evaluation starts a binding or re-reads one that already ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// A binding is evaluated for the first time: a failed call it asks for is sent again.
    First,
    /// A binding that ran is evaluated once more: a failed call stays failed, and is not reported.
    Again,
}

/// What evaluating a binding gave.
#[non_exhaustive]
#[derive(Debug)]
pub struct Resolved {
    /// The evaluated value; each failed or waiting binding in it is `null`.
    pub value: Value,
    /// Whether a call waits for the agent.
    pub pending: bool,
    /// The calls sent to the agent and the errors to report; nothing settles here.
    pub outcome: Outcome,
}

impl MessageProcessor {
    /// `value` evaluated as a binding of surface `surface_id`, calls to the agent shared by key.
    ///
    /// Identical calls of one surface share one request, and the answer is kept: a later binding
    /// with the same call reads it. A call that failed stays failed on [`Pass::Again`], so a
    /// binding that reads an unrelated path does not send it again; [`Pass::First`] forgets the
    /// failure of each call it asks for and sends it anew. Failed bindings are in
    /// `outcome.errors`, not an error here.
    ///
    /// # Errors
    ///
    /// An `IntegrityError` when the processor holds no surface `surface_id`.
    pub fn evaluate_reactive(
        &mut self,
        surface_id: &str,
        value: &Value,
        pass: Pass,
    ) -> Result<Resolved, Error> {
        let surface = self.surfaces.get(surface_id).ok_or_else(|| {
            Error::from(ProcessFailure::SurfaceNotFound {
                id: surface_id.into(),
            })
            .with_surface(surface_id)
        })?;
        let scope = Scope::new(surface.id(), surface.catalog_id(), surface.data_model());
        self.calls.at(self.clock.now_ms());
        let mut outcome = Outcome::default();
        let mut router = self.calls.router(surface_id, &mut outcome.outbound);
        if pass == Pass::First {
            router = router.forgetting_failures();
        }
        let evaluation = Evaluator::new(&self.catalogs, &self.functions).evaluate_routed(
            value,
            &scope,
            &mut router,
        );
        outcome.errors = evaluation
            .errors
            .into_iter()
            .map(|error| error.with_surface(surface_id))
            .collect();
        Ok(Resolved {
            value: evaluation.value,
            pending: evaluation.pending,
            outcome,
        })
    }
}

#[cfg(test)]
#[path = "reactive_tests.rs"]
mod tests;
