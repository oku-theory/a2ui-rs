//! Evaluation of dynamic values: literals, `@path` and `@call` bindings, nested.
//!
//! `scope` holds where a value is evaluated, `call` the function calls and `@index`, `select`
//! which catalog a component or call resolves in, `budget` the steps an evaluation may run. A
//! failed binding becomes `null` and one error; its siblings are still evaluated.

mod budget;
mod call;
mod call_route;
mod entry;
mod reads;
mod route;
mod scope;
mod select;
#[cfg(test)]
pub(crate) mod test_support;
mod write;

use std::cell::RefCell;

use serde_json::{Map, Value};

use crate::catalog::CatalogSet;
use crate::context::resolve_path;
use crate::error::{Error, EvalFailure, ProcessFailure};
use crate::function::FunctionRegistry;
use crate::keys::{CALL_KEY, PATH_KEY};
use crate::pointer::Pointer;
use crate::rpc::CallKey;

use budget::Budget;
use reads::Seen;
use route::NoRoute;

pub(crate) use entry::{Called, Request};
pub(crate) use route::not_routed;
pub use route::{AgentRequest, Mode, Routed, Router};
pub use scope::Scope;
pub use select::{select_catalog, select_supported};

/// Deepest nesting of objects, arrays, call arguments and template parts an evaluation enters.
pub const MAX_EVALUATION_DEPTH: usize = 100;

/// Most function calls and template parts one evaluation runs, nested ones included.
///
/// Depth alone does not bound the work: a `formatString` template read from the data model can
/// call `formatString` twice on the next entry, doubling the work at each level. One budget is
/// shared by an evaluation and every template it interpolates; past it, the evaluation records
/// one `RECURSION_LIMIT_EXCEEDED` error and each binding still to run is `null`.
pub const MAX_EVALUATION_STEPS: usize = 10_000;

/// Longest text, in UTF-8 bytes, one interpolation produces: the default message size, 1 MiB.
///
/// A template of [`crate::MAX_TEMPLATE_CHARS`] characters can repeat one data string in each of
/// its parts, so its text can be a thousand times the data it reads. Text past this cap is an
/// `EXPRESSION_ERROR`, raised before the part that would cross it is appended.
pub const MAX_INTERPOLATED_BYTES: usize = 1_048_576;

/// What evaluating a value gave: the value, and every error raised on the way.
#[non_exhaustive]
#[derive(Debug)]
pub struct Evaluation {
    /// The evaluated value; each failed binding in it is `null`.
    pub value: Value,
    /// One error per failed binding, in evaluation order.
    pub errors: Vec<Error>,
    /// Whether a call waits for the agent: its value, and every value it feeds, is `null`.
    pub pending: bool,
    /// Whether a call ended on a failure reported before; any other error is in `errors` only.
    ///
    /// The failed binding is `null` in `value`, as a waiting one is.
    pub failed: bool,
    /// The data model writes functions asked for, in order; only an imperative scope allows any.
    pub writes: Vec<(Pointer, Value)>,
    /// The absolute data paths the evaluation read, sorted, once each; a path with no value counts.
    ///
    /// Complete for what the value depends on: path bindings, template interpolations, call
    /// arguments and the item `@index` answers for (read as that item's path, so a write under
    /// the item also refreshes it). A malformed path is not listed: no write can match it.
    pub reads: Vec<Pointer>,
    /// The agent calls the router was asked for, sorted, once each, however it answered.
    ///
    /// A call whose arguments are pending, halted, errored or fail their schema is never asked
    /// for, so it is absent; the reads of those arguments are listed.
    pub(crate) calls: Vec<CallKey>,
}

/// Evaluates dynamic values against loaded catalogs and bound implementations.
///
/// A call's policy (`allowedCallers`, `requiresUserActivation`) is read from the `FunctionDef`
/// of the catalog in `catalogs` it resolves to, never from the registry.
#[derive(Debug, Clone, Copy)]
pub struct Evaluator<'a> {
    catalogs: &'a CatalogSet,
    functions: &'a FunctionRegistry,
}

impl<'a> Evaluator<'a> {
    /// An evaluator resolving calls in `catalogs` and running `functions`.
    pub fn new(catalogs: &'a CatalogSet, functions: &'a FunctionRegistry) -> Self {
        Self {
            catalogs,
            functions,
        }
    }

    /// `value` evaluated in `scope`.
    ///
    /// An object with a string `@path` reads the data model (a missing value is `null`); one
    /// with `@call` calls a function, its arguments evaluated first; any other object is
    /// evaluated member by member, one `@` stripped from keys starting `@@` (`@@<k>` beside
    /// `@<k>` is an error and `@<k>` becomes `null`); arrays item by item. Nesting past
    /// [`MAX_EVALUATION_DEPTH`] is a `RECURSION_LIMIT_EXCEEDED` error.
    ///
    /// The evaluation, templates interpolated by its calls included, runs at most
    /// [`MAX_EVALUATION_STEPS`] function calls and template parts. The step past it records one
    /// `RECURSION_LIMIT_EXCEEDED` error, last; every binding left to run is then `null` and adds
    /// no error, so the walk ends in time linear in what remains of `value`.
    ///
    /// A call with no implementation is an `EXPRESSION_ERROR` naming the function: nothing
    /// routes it. [`Evaluator::evaluate_routed`] gives it to the agent.
    pub fn evaluate(&self, value: &Value, scope: &Scope<'_>) -> Evaluation {
        self.evaluate_routed(value, scope, &mut NoRoute)
    }

    /// `value` evaluated in `scope`, a call with no implementation asked of `router`.
    ///
    /// The order for such a call: its catalog, its declaration (an `agentOnly` function, or one
    /// needing a user activation the scope lacks, is refused and never sent), its arguments,
    /// then, for a declared function, the argument schema; only then `router`. A failed argument
    /// ends the call with no further error, a pending one makes it pending without running it
    /// (siblings still evaluate). `@index` and template parts never route. The router is asked
    /// in [`Mode::Imperative`] when `scope` is [`Scope::imperative`], else [`Mode::Reactive`];
    /// every call it is asked for is a step of the [`MAX_EVALUATION_STEPS`] budget.
    ///
    /// A function the catalog does not declare always routes: declaring one is what applies
    /// `agentOnly` and activation rules. `writes` holds what the calls that
    /// completed asked for, even when `errors` is not empty; a function that fails asks for none.
    pub fn evaluate_routed(
        &self,
        value: &Value,
        scope: &Scope<'_>,
        router: &mut dyn Router,
    ) -> Evaluation {
        let budget = Budget::default();
        let router: &mut dyn Router = &mut *router;
        let router = RefCell::new(router);
        let writes = RefCell::new(Vec::new());
        let recovered = RefCell::new(Vec::new());
        let seen = RefCell::new(Seen::default());
        let mut walk = Walk {
            frame: Frame {
                evaluator: *self,
                scope,
                budget: &budget,
                router: &router,
                writes: &writes,
                recovered: &recovered,
                seen: &seen,
            },
            errors: Vec::new(),
            pending: 0,
            halted: 0,
        };
        let value = walk.value(value, 0);
        let pending = walk.pending > 0;
        let halted = walk.halted > 0;
        let mut errors = walk.errors;
        if budget.exhausted() {
            errors.push(budget::over_budget());
        }
        let (reads, calls) = seen.into_inner().into_parts();
        Evaluation {
            value,
            failed: halted,
            errors,
            pending,
            writes: writes.into_inner(),
            reads,
            calls,
        }
    }
}

/// An evaluator, the scope it evaluates in, the step budget, the router and the writes its
/// evaluation shares.
#[derive(Clone, Copy)]
struct Frame<'w> {
    evaluator: Evaluator<'w>,
    scope: &'w Scope<'w>,
    budget: &'w Budget,
    // The walk is single-threaded and the router is borrowed for one `agent_call` at a time,
    // which never re-enters the walk.
    router: &'w RefCell<&'w mut dyn Router>,
    writes: &'w RefCell<Vec<(Pointer, Value)>>,
    /// Errors of template parts that rendered empty, for the enclosing local call to report.
    recovered: &'w RefCell<Vec<Error>>,
    /// The paths read and the calls asked for, for the evaluation to report.
    seen: &'w RefCell<Seen>,
}

/// One evaluation in progress, collecting the errors of failed bindings.
struct Walk<'w> {
    frame: Frame<'w>,
    errors: Vec<Error>,
    /// How many calls so far waited for the agent; an enclosing call reads the change.
    pending: usize,
    /// How many routed calls ended on a failure reported before; no error marks them.
    halted: usize,
}

impl Walk<'_> {
    // The recursive methods keep their frames small (a wasm stack is 1 MiB): error building
    // and non-recursive work live in helpers that return before the walk descends.

    /// `value`, below `depth` entered levels.
    ///
    /// The depth is checked before descending, so the recursion stays within the limit.
    fn value(&mut self, value: &Value, depth: usize) -> Value {
        match value {
            Value::Object(_) | Value::Array(_) if depth >= MAX_EVALUATION_DEPTH => self.too_deep(),
            Value::Object(map) => self.object(map, depth + 1),
            Value::Array(items) => self.array(items, depth + 1),
            scalar => scalar.clone(),
        }
    }

    /// The array `items`, entered at `depth`, item by item.
    fn array(&mut self, items: &[Value], depth: usize) -> Value {
        let mut values = Vec::with_capacity(items.len());
        for item in items {
            values.push(self.value(item, depth));
        }
        Value::Array(values)
    }

    /// The object `map`, entered at `depth`: a path binding, a call or plain members.
    fn object(&mut self, map: &Map<String, Value>, depth: usize) -> Value {
        if let Some(Value::String(path)) = map.get(PATH_KEY) {
            self.binding(path)
        } else if map.contains_key(CALL_KEY) {
            let called = self.call(map, depth);
            self.settle(called)
        } else {
            self.members(map, depth)
        }
    }

    /// The members of `map`, entered at `depth`, one `@` stripped from keys starting `@@`.
    fn members(&mut self, map: &Map<String, Value>, depth: usize) -> Value {
        let mut members = Map::new();
        for (key, value) in map {
            let value = self.value(value, depth);
            members.insert(unescaped(key).to_owned(), value);
        }
        self.collisions(map, &mut members);
        Value::Object(members)
    }

    /// Nulls each member of `members` two keys of `map` unescape to, recording an error.
    ///
    /// `@@<k>` beside a plain `@<k>` would overwrite one with the other, so neither is kept;
    /// `@@@<k>` beside `@@<k>` unescape to distinct keys.
    fn collisions(&mut self, map: &Map<String, Value>, members: &mut Map<String, Value>) {
        for escaped in map.keys().filter(|key| unescaped(key) != key.as_str()) {
            let plain = unescaped(escaped);
            if map.contains_key(plain) && unescaped(plain) == plain {
                let failure = ProcessFailure::EscapedKeyCollision {
                    escaped: escaped.into(),
                    plain: plain.into(),
                };
                self.errors.push(failure.into());
                members.insert(plain.to_owned(), Value::Null);
            }
        }
    }

    /// The path binding `path`, or `null` with its error recorded.
    fn binding(&mut self, path: &str) -> Value {
        let read = self.path(path);
        self.settle(read)
    }

    /// `null`, recording that the walk went past [`MAX_EVALUATION_DEPTH`].
    fn too_deep(&mut self) -> Value {
        self.settle(Err(too_deep()))
    }

    /// The data at `path`, resolved against the scope's base; `null` when absent.
    fn path(&self, path: &str) -> Result<Value, Error> {
        let scope = self.frame.scope;
        let pointer = resolve_path(path, scope.base())?;
        self.frame.seen.borrow_mut().read(&pointer);
        Ok(scope.data().get(&pointer).cloned().unwrap_or(Value::Null))
    }

    /// The value of `result`, or `null` with its error recorded.
    ///
    /// Once the budget is exhausted every binding is `null` and records nothing: what fails
    /// then fails for want of steps, which [`Evaluator::evaluate`] reports once.
    fn settle(&mut self, result: Result<Value, Error>) -> Value {
        if self.frame.budget.exhausted() {
            return Value::Null;
        }
        result.unwrap_or_else(|error| {
            self.errors.push(error);
            Value::Null
        })
    }
}

/// `key` with one `@` stripped when it starts `@@`.
fn unescaped(key: &str) -> &str {
    match key.strip_prefix('@') {
        Some(rest) if rest.starts_with('@') => rest,
        _ => key,
    }
}

/// The error of a value nested past [`MAX_EVALUATION_DEPTH`].
fn too_deep() -> Error {
    EvalFailure::Depth {
        limit: MAX_EVALUATION_DEPTH,
    }
    .into()
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
