//! Running a function the agent asked for: its arguments, schema and implementation.

use std::cell::RefCell;

use serde_json::{Map, Value};

use super::call::Arguments;
use super::reads::Seen;
use super::{Budget, Evaluator, Frame, Router, Scope, Walk, budget};
use crate::catalog::{Catalog, FunctionDef};
use crate::error::Error;
use crate::function::{CallContext, Implementation};

/// The function the agent called, resolved, and its raw arguments.
pub(crate) struct Request<'a> {
    /// The catalog that declares the function.
    pub(crate) catalog: &'a Catalog,
    /// The function's declaration.
    pub(crate) function: &'a FunctionDef,
    /// The implementation bound to the function.
    pub(crate) implementation: &'a Implementation,
    /// The call's `args`, if it has any.
    pub(crate) args: Option<&'a Map<String, Value>>,
}

/// How running a function the agent asked for ended.
#[derive(Debug)]
pub(crate) enum Called {
    /// The function returned this value.
    Done(Value),
    /// An argument waits for the agent; run the call again once it answers.
    Pending,
    /// The arguments break the function's schema.
    Invalid(Error),
    /// An argument failed to evaluate, with its error.
    Args(Error),
    /// The function failed, or an argument's call ended on a failure reported before.
    Failed,
}

impl Evaluator<'_> {
    /// Runs `request` in `scope`, an argument with no implementation asked of `router`.
    ///
    /// The renderer's policy for a call it makes itself (`agentOnly`) does not apply: the agent
    /// is the caller. Arguments evaluate first, the declared schema validates them, then the
    /// implementation runs. The caller has already checked who may call and the user activation.
    pub(crate) fn call_function(
        &self,
        request: &Request<'_>,
        scope: &Scope<'_>,
        router: &mut dyn Router,
    ) -> Called {
        let budget = Budget::default();
        let router: &mut dyn Router = &mut *router;
        let router = RefCell::new(router);
        let writes = RefCell::new(Vec::new());
        let recovered = RefCell::new(Vec::new());
        // An imperative call returns no reads or calls, so nothing reads this record.
        let seen = RefCell::new(Seen::default());
        let frame = Frame {
            evaluator: *self,
            scope,
            budget: &budget,
            router: &router,
            writes: &writes,
            recovered: &recovered,
            seen: &seen,
        };
        let mut walk = Walk {
            frame,
            errors: Vec::new(),
            pending: 0,
            halted: 0,
        };
        let args = walk.arguments(Arguments::Json(request.args), 0);
        if budget.exhausted() {
            return Called::Args(budget::over_budget());
        }
        if let Some(error) = walk.errors.into_iter().next() {
            return Called::Args(error);
        }
        if walk.halted > 0 {
            return Called::Failed;
        }
        if walk.pending > 0 {
            return Called::Pending;
        }
        let args = match request.function.validate_args(&args) {
            Ok(args) => args,
            Err(error) => return Called::Invalid(error),
        };
        let mut context = CallContext::new(
            scope.user_activation(),
            scope.surface_id(),
            request.catalog.id(),
            0,
            &frame,
            &frame,
        );
        match (request.implementation)(&args, &mut context) {
            Ok(value) => Called::Done(value),
            Err(_) => Called::Failed,
        }
    }
}

#[cfg(test)]
#[path = "entry_tests.rs"]
mod tests;
