//! Function calls: catalog selection, policy checks, local runs, `@index` and templates.

use serde_json::{Map, Value};
use snafu::OptionExt;

use super::{Frame, MAX_EVALUATION_DEPTH, Walk, budget};
use crate::catalog::{AllowedCallers, Catalog, FunctionDef};
use crate::coerce;
use crate::error::{CallShapeSnafu, Error, EvalFailure, ProcessFailure};
use crate::expression::Expr;
use crate::function::{Args, CallContext, Implementation, Interpolate};
use crate::keys::CALL_KEY;
use crate::quoted::{Quoted, reason};

use super::select::select_catalog;

/// The system function giving the current template item's position.
const INDEX: &str = "@index";

/// The unevaluated arguments of a call.
#[derive(Clone, Copy)]
pub(super) enum Arguments<'v> {
    /// The `args` object of a JSON call, if it has one.
    Json(Option<&'v Map<String, Value>>),
    /// The arguments of a template call, whose nested calls run in `catalog`.
    Template {
        args: &'v [(String, Expr)],
        catalog: &'v str,
    },
}

/// A JSON call's parts, its shape checked.
struct Parsed<'v> {
    name: &'v str,
    own: Option<&'v str>,
    args: Option<&'v Map<String, Value>>,
}

/// The parts of the JSON call `map`; `@index` keeps no `catalogId`, as it never resolves one.
///
/// # Errors
///
/// A `VALIDATION_FAILED` error when `@call` is not a string, `args` not an object or
/// `catalogId` not a string.
fn parse(map: &Map<String, Value>) -> Result<Parsed<'_>, Error> {
    let name = map
        .get(CALL_KEY)
        .and_then(Value::as_str)
        .context(CallShapeSnafu {
            reason: "@call must be a string",
        })?;
    let args = match map.get("args") {
        None => None,
        Some(Value::Object(args)) => Some(args),
        Some(_) => {
            let reason = reason!["args of '", Quoted::new(name), "' must be an object"];
            return Err(CallShapeSnafu { reason }.build().into());
        }
    };
    let own = match map.get("catalogId") {
        _ if name == INDEX => None,
        None => None,
        Some(Value::String(id)) => Some(id.as_str()),
        Some(_) => {
            let reason = reason!["catalogId of '", Quoted::new(name), "' must be a string"];
            return Err(CallShapeSnafu { reason }.build().into());
        }
    };
    Ok(Parsed { name, own, args })
}

impl<'w> Walk<'w> {
    // Like `value` and `object`, these recurse; `parse` and `resolve` keep the error building
    // out of their frames.

    /// The JSON call `map`, entered at `depth`, one step of the budget.
    ///
    /// A call naming no `catalogId` runs in the surface default, never in an enclosing call's.
    pub(super) fn call(&mut self, map: &Map<String, Value>, depth: usize) -> Result<Value, Error> {
        self.frame.budget.step()?;
        let Parsed { name, own, args } = parse(map)?;
        let args = Arguments::Json(args);
        if name == INDEX {
            self.index(args, depth)
        } else {
            self.run(name, own, args, depth)
        }
    }

    /// Resolves `name`, checks the policy its declaration sets, then runs it locally or routes it.
    ///
    /// A function the catalog does not declare has no implementation the renderer may trust:
    /// whatever the registry holds under its name is ignored and the call routes.
    fn run(
        &mut self,
        name: &str,
        own: Option<&str>,
        args: Arguments<'_>,
        depth: usize,
    ) -> Result<Value, Error> {
        let catalog = self.catalog(name, own)?;
        let function = catalog.function(name);
        if let Some(function) = function {
            self.policy(name, function)?;
        }
        let evaluator = self.frame.evaluator;
        let implementation = function.and_then(|function| {
            evaluator
                .functions
                .implementation(catalog.id(), name)
                .map(|implementation| (function, implementation))
        });
        match implementation {
            Some((function, implementation)) => {
                self.local(implementation, (name, function), catalog, args, depth)
            }
            None => self.route(catalog, function, name, args, depth),
        }
    }

    /// `implementation` run on the evaluated `args`, unless an argument failed or waits for the agent.
    fn local(
        &mut self,
        implementation: &Implementation,
        (name, function): (&str, &FunctionDef),
        catalog: &Catalog,
        args: Arguments<'_>,
        depth: usize,
    ) -> Result<Value, Error> {
        let (errors, pending, halted) = (self.errors.len(), self.pending, self.halted);
        let args = self.arguments(args, depth);
        if self.errors.len() > errors || self.pending > pending || self.halted > halted {
            return Ok(Value::Null);
        }
        if let Some(missing) = function.missing_argument(&args) {
            let violation = format!("'{missing}' is a required property");
            return Err(EvalFailure::ArgsInvalid {
                name: name.into(),
                violation: violation.as_str().into(),
            }
            .into());
        }
        let frame = self.frame;
        let scope = frame.scope;
        let mut context = CallContext::new(
            scope.user_activation(),
            scope.surface_id(),
            catalog.id(),
            depth,
            &frame,
            &frame,
        );
        let written = frame.writes.borrow().len();
        let recovered = frame.recovered.borrow().len();
        let result = implementation(&args, &mut context);
        if result.is_err() {
            frame.writes.borrow_mut().truncate(written);
        }
        self.errors
            .extend(frame.recovered.borrow_mut().drain(recovered..));
        result
    }

    /// The catalog `name` resolves in: `own`, else the surface default.
    ///
    /// # Errors
    ///
    /// No catalog selected, or the one selected is not loaded.
    fn catalog(&self, name: &str, own: Option<&str>) -> Result<&'w Catalog, Error> {
        let Frame {
            evaluator, scope, ..
        } = self.frame;
        let unresolved = |cause: Error| -> Error {
            EvalFailure::CatalogUnresolved {
                cause: Box::new(cause),
            }
            .into()
        };
        let id = select_catalog(
            own,
            scope.default_catalog(),
            scope.surface_id(),
            "function",
            name,
        )
        .map_err(unresolved)?;
        evaluator
            .catalogs
            .get(id)
            .ok_or_else(|| unresolved(ProcessFailure::CatalogNotFound { id: id.into() }.into()))
    }

    /// Whether the renderer may call `function` from this scope.
    ///
    /// # Errors
    ///
    /// An `agentOnly` function, or one requiring a user activation the scope does not hold.
    fn policy(&self, name: &str, function: &FunctionDef) -> Result<(), Error> {
        if function.allowed_callers() == AllowedCallers::AgentOnly {
            return Err(EvalFailure::RendererForbidden { name: name.into() }.into());
        }
        if function.requires_user_activation() && !self.frame.scope.user_activation() {
            return Err(EvalFailure::ActivationRequired { name: name.into() }.into());
        }
        Ok(())
    }

    /// The template item's position plus the integral `offset` argument (default 0).
    fn index(&mut self, args: Arguments<'_>, depth: usize) -> Result<Value, Error> {
        let index = self
            .frame
            .scope
            .index()
            .ok_or(EvalFailure::IndexOutsideTemplate)?;
        self.frame.seen.borrow_mut().read(self.frame.scope.base());
        let args = self.arguments(args, depth);
        position(index, &args)
    }

    /// Each argument evaluated, a failed one `null` with its error recorded.
    pub(super) fn arguments(&mut self, args: Arguments<'_>, depth: usize) -> Args {
        let mut values = Args::new();
        match args {
            Arguments::Json(None) => {}
            Arguments::Json(Some(args)) => {
                for (key, value) in args {
                    let value = self.value(value, depth);
                    values.insert(key.clone(), value);
                }
            }
            Arguments::Template { args, catalog } => {
                for (key, expr) in args {
                    let value = self.expr(expr, catalog, depth);
                    values.insert(key.clone(), value);
                }
            }
        }
        values
    }

    /// The template part `expr`, below `depth` entered levels, one step of the budget; its calls
    /// run in `catalog`.
    fn expr(&mut self, expr: &Expr, catalog: &str, depth: usize) -> Value {
        if depth >= MAX_EVALUATION_DEPTH {
            return self.too_deep();
        }
        if let Err(error) = self.frame.budget.step() {
            return self.settle(Err(error));
        }
        let depth = depth + 1;
        let result = match expr {
            Expr::Literal(value) => Ok(value.clone()),
            Expr::Path(path) => self.path(path),
            Expr::Call { name, args } => {
                let args = Arguments::Template { args, catalog };
                if name == INDEX {
                    self.index(args, depth)
                } else {
                    self.run(name, Some(catalog), args, depth)
                }
            }
        };
        self.settle(result)
    }
}

/// `index` plus the `offset` of `args`: 0 when absent, else an integer.
///
/// # Errors
///
/// An `EXPRESSION_ERROR` when the offset is not an integer.
fn position(index: usize, args: &Args) -> Result<Value, Error> {
    let offset = match args.get("offset") {
        None => 0,
        Some(offset) => {
            integer(offset).ok_or_else(|| Error::function(INDEX, "offset must be an integer"))?
        }
    };
    // Indices are capped at `MAX_LIST_INDEX` and offsets at ±2^53: no `i64` overflow.
    i64::try_from(index)
        .ok()
        .and_then(|index| index.checked_add(offset))
        .map(Value::from)
        .ok_or_else(|| Error::function(INDEX, "position out of range"))
}

/// Largest magnitude an `f64` holds every integer up to: 2^53.
const EXACT_F64: f64 = 9_007_199_254_740_992.0;

/// `value` as an integer, when [`coerce::number`] gives an integral one within ±2^53.
fn integer(value: &Value) -> Option<i64> {
    let number = coerce::number(value)?;
    // Integral and within ±2^53, so the conversion is exact.
    (number.fract() == 0.0 && number.abs() <= EXACT_F64).then_some(number as i64)
}

impl Interpolate for Frame<'_> {
    fn part(&self, part: &Expr, catalog_id: &str, depth: usize) -> Result<Value, Error> {
        let mut walk = Walk {
            frame: *self,
            errors: Vec::new(),
            pending: 0,
            halted: 0,
        };
        let value = walk.expr(part, catalog_id, depth);
        if self.budget.exhausted() {
            // The walk recorded nothing; failing here stops the template at once.
            return Err(budget::over_budget());
        }
        match walk.errors.into_iter().next() {
            Some(first) if first.is_not_routed() => {
                // A part nothing can run renders empty; the call reports why once it ends.
                self.recovered.borrow_mut().push(first);
                Ok(Value::Null)
            }
            Some(first) => Err(first),
            None => Ok(value),
        }
    }
}

#[cfg(test)]
#[path = "call_tests.rs"]
mod tests;
