//! Evaluates a binding the way a node does: calls to the agent are shared and their answers kept.

use serde_json::Value;

use super::{MessageProcessor, Outcome};
use crate::catalog::CatalogSet;
use crate::error::{Error, ProcessFailure};
use crate::evaluate::{Evaluator, Router, Scope};
use crate::function::FunctionRegistry;
use crate::pointer::Pointer;
use crate::rpc::CallKey;
use crate::surface::Surface;

/// Where a binding is evaluated: the data path relative paths start at, and the `@index` item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScopeSpec {
    /// Where relative paths start: the root, or a template item.
    pub(crate) base: Pointer,
    /// The position of the template item, if inside one.
    pub(crate) index: Option<usize>,
}

impl ScopeSpec {
    /// The root scope, outside any template.
    pub(crate) fn root() -> Self {
        Self {
            base: Pointer::root(),
            index: None,
        }
    }
}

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
    /// Whether a call ended on a failure reported before.
    pub failed: bool,
    /// The calls sent to the agent and the errors to report; nothing settles here.
    pub outcome: Outcome,
    /// The absolute data paths the evaluation read, sorted, once each.
    pub reads: Vec<Pointer>,
    /// The agent calls it asked for, sorted, once each, whether sent, shared or answered.
    pub(crate) calls: Vec<CallKey>,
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
        self.evaluate_scoped(surface_id, value, ScopeSpec::root(), pass)
    }

    /// [`MessageProcessor::evaluate_reactive`] in the scope `spec`: a template item's.
    ///
    /// # Errors
    ///
    /// An `IntegrityError` when the processor holds no surface `surface_id`.
    pub(crate) fn evaluate_scoped(
        &mut self,
        surface_id: &str,
        value: &Value,
        spec: ScopeSpec,
        pass: Pass,
    ) -> Result<Resolved, Error> {
        let surface = self.surfaces.get(surface_id).ok_or_else(|| {
            Error::from(ProcessFailure::SurfaceNotFound {
                id: surface_id.into(),
            })
            .with_surface(surface_id)
        })?;
        self.calls.at(self.clock.now_ms());
        let mut outbound = Vec::new();
        let mut router = self.calls.router(surface_id, &mut outbound);
        if pass == Pass::First {
            router = router.forgetting_failures();
        }
        let mut resolved = Evaluating {
            catalogs: &self.catalogs,
            functions: &self.functions,
        }
        .evaluate(surface, value, spec, &mut router);
        resolved.outcome.outbound = outbound;
        Ok(resolved)
    }
}

/// The parts of a processor that evaluating a binding reads, borrowed apart from its surfaces.
///
/// It lets a surface the processor does not hold yet be evaluated: a tree is built before its
/// surface is inserted.
pub(super) struct Evaluating<'a> {
    pub(super) catalogs: &'a CatalogSet,
    pub(super) functions: &'a FunctionRegistry,
}

impl Evaluating<'_> {
    /// `value` evaluated in `spec`'s scope of `surface`, its calls asked of `router`.
    ///
    /// The outcome holds the errors only: the caller takes the messages `router` sent.
    pub(super) fn evaluate(
        self,
        surface: &Surface,
        value: &Value,
        spec: ScopeSpec,
        router: &mut dyn Router,
    ) -> Resolved {
        let scope = Scope::new(surface.id(), surface.catalog_id(), surface.data_model())
            .at(spec.base, spec.index);
        let evaluation =
            Evaluator::new(self.catalogs, self.functions).evaluate_routed(value, &scope, router);
        let outcome = Outcome {
            errors: evaluation
                .errors
                .into_iter()
                .map(|error| error.with_surface(surface.id()))
                .collect(),
            ..Outcome::default()
        };
        Resolved {
            value: evaluation.value,
            pending: evaluation.pending,
            failed: evaluation.failed,
            outcome,
            reads: evaluation.reads,
            calls: evaluation.calls,
        }
    }
}

#[cfg(test)]
#[path = "reactive_tests.rs"]
mod tests;
