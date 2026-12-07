//! A call with no implementation: its arguments, then the router.

use serde_json::Value;

use super::call::Arguments;
use super::{Mode, Routed, Walk, not_routed};
use crate::catalog::{Catalog, FunctionDef};
use crate::error::{Error, EvalFailure};
use crate::evaluate::AgentRequest;

impl Walk<'_> {
    /// The call to `name` of `catalog`, which nothing local runs, asked of the router.
    ///
    /// Its arguments evaluate first. A failed one ends the call with `null` and no further
    /// error; a pending one leaves it pending. A declared function's arguments are then
    /// validated against its schema, defaults applied.
    ///
    /// # Errors
    ///
    /// A template call or a reserved `@` system function, which never route; arguments that
    /// break the declared schema; the router's failure.
    pub(super) fn route(
        &mut self,
        catalog: &Catalog,
        function: Option<&FunctionDef>,
        name: &str,
        args: Arguments<'_>,
        depth: usize,
    ) -> Result<Value, Error> {
        if name.starts_with('@') || matches!(args, Arguments::Template { .. }) {
            return Err(not_routed(name));
        }
        let (errors, pending, halted) = (self.errors.len(), self.pending, self.halted);
        let args = self.arguments(args, depth);
        if self.frame.budget.exhausted()
            || self.errors.len() > errors
            || self.pending > pending
            || self.halted > halted
        {
            return Ok(Value::Null);
        }
        let args = match function {
            Some(function) => function
                .validate_args(&args)
                .map_err(|error| invalid(name, &error))?,
            None => args,
        };
        let request = AgentRequest {
            catalog_id: catalog.id().to_owned(),
            name: name.to_owned(),
            args,
        };
        self.frame.seen.borrow_mut().call(&request);
        let mode = if self.frame.scope.is_imperative() {
            Mode::Imperative
        } else {
            Mode::Reactive
        };
        match self.frame.router.borrow_mut().agent_call(request, mode) {
            Routed::Pending => {
                self.pending += 1;
                Ok(Value::Null)
            }
            Routed::Value(value) => Ok(value),
            Routed::Failed { reported: true, .. } => {
                self.halted += 1;
                Ok(Value::Null)
            }
            Routed::Failed { error, .. } => Err(error),
        }
    }
}

/// The error of `name`'s arguments breaking the schema `violation` describes.
fn invalid(name: &str, violation: &Error) -> Error {
    EvalFailure::ArgsInvalid {
        name: name.into(),
        violation: violation.to_string().as_str().into(),
    }
    .into()
}

#[cfg(test)]
#[path = "call_route_tests.rs"]
mod tests;
