//! Catalogs, implementations and assertions shared by the evaluation unit tests.

use serde_json::{Value, json};
use speculoos::prelude::*;

use super::{AgentRequest, Evaluation, Evaluator, Mode, Routed, Router, Scope};
use crate::catalog::test_support::{load, v10};
use crate::{Catalog, CatalogSet, Error, FunctionRegistry, coerce};

/// Catalog `id` declaring `echo` (called by `echo_callers`), `site`, `fmt`, `store`, the
/// `agentOnly` `secret`, the `requiresUserActivation` `open`, the schema-only `ghost` and
/// `lookup`, which has no implementation and an argument schema (`q` required, `n` default 5).
pub(crate) fn declaring(id: &str, echo_callers: &str) -> Catalog {
    let plain = json!({"type": "object"});
    load(v10(json!({"catalogId": id, "functions": {
        "echo": {"type": "object", "allowedCallers": echo_callers},
        "site": plain, "fmt": plain, "ghost": plain, "store": plain,
        "lookup": {"type": "object", "properties": {
            "@call": {"const": "lookup"},
            "args": {"type": "object", "properties": {
                "q": {"type": "string"},
                "n": {"type": "integer", "default": 5}
            }, "required": ["q"], "additionalProperties": false}
        }, "required": ["@call", "args"]},
        "secret": {"type": "object", "allowedCallers": "agentOnly"},
        "open": {"type": "object", "requiresUserActivation": true}
    }})))
    .unwrap()
}

/// [`declaring`] `id` with a renderer-callable `echo`.
pub(crate) fn catalog(id: &str) -> Catalog {
    declaring(id, "rendererOnly")
}

/// [`declaring`] `id` with an `agentOnly` `echo`.
pub(crate) fn agent_only_echo(id: &str) -> Catalog {
    declaring(id, "agentOnly")
}

/// A set holding catalogs `c` and `d`.
pub(crate) fn catalogs() -> CatalogSet {
    let mut set = CatalogSet::new();
    set.insert(catalog("c")).unwrap();
    set.insert(catalog("d")).unwrap();
    set
}

/// Every function but `ghost` and `lookup` bound on `catalog`.
///
/// `store` writes its `value` argument at its `path` argument and gives `null`.
/// `echo` gives `{"catalog": <id it ran in>, "value": <its value argument>}`, `site` the id it
/// ran in, `fmt` its `value` interpolated, `open` `"opened"` and `secret` `"secret"`.
pub(crate) fn bind(registry: &mut FunctionRegistry, catalog: &Catalog) {
    registry
        .register(catalog, "echo", |args, context| {
            let value = args.get("value").cloned().unwrap_or(Value::Null);
            Ok(json!({"catalog": context.catalog_id(), "value": value}))
        })
        .unwrap();
    registry
        .register(catalog, "site", |_, context| {
            Ok(Value::from(context.catalog_id()))
        })
        .unwrap();
    registry
        .register(catalog, "fmt", |args, context| {
            let template = coerce::text(args.get("value").unwrap_or(&Value::Null));
            Ok(Value::String(context.interpolate(&template)?))
        })
        .unwrap();
    registry
        .register(catalog, "store", |args, context| {
            let path = coerce::text(args.get("path").unwrap_or(&Value::Null));
            context.set_data(&path, args.get("value").cloned().unwrap_or(Value::Null))?;
            Ok(Value::Null)
        })
        .unwrap();
    registry
        .register(catalog, "open", |_, _| Ok(json!("opened")))
        .unwrap();
    registry
        .register(catalog, "secret", |_, _| Ok(json!("secret")))
        .unwrap();
}

/// A registry binding [`bind`]'s functions on catalogs `c` and `d`.
pub(crate) fn registry() -> FunctionRegistry {
    let mut registry = FunctionRegistry::new();
    bind(&mut registry, &catalog("c"));
    bind(&mut registry, &catalog("d"));
    registry
}

/// `value` evaluated in `scope` against [`catalogs`] and [`registry`].
pub(crate) fn evaluate(value: &Value, scope: &Scope<'_>) -> Evaluation {
    let catalogs = catalogs();
    let functions = registry();
    Evaluator::new(&catalogs, &functions).evaluate(value, scope)
}

/// What a [`Recorder`] answers for each request.
type Answer = Box<dyn FnMut(&AgentRequest) -> Routed>;

/// A router that records every request it is asked for and answers from a closure.
pub(crate) struct Recorder {
    /// The requests asked for, in order, with the mode of each.
    pub(crate) asked: Vec<(AgentRequest, Mode)>,
    answer: Answer,
}

impl Recorder {
    /// A router answering every request with `answer`.
    pub(crate) fn new(answer: impl FnMut(&AgentRequest) -> Routed + 'static) -> Self {
        Self {
            asked: Vec::new(),
            answer: Box::new(answer),
        }
    }

    /// A router leaving every call pending.
    pub(crate) fn pending() -> Self {
        Self::new(|_| Routed::Pending)
    }
}

impl Router for Recorder {
    fn agent_call(&mut self, request: AgentRequest, mode: Mode) -> Routed {
        let routed = (self.answer)(&request);
        self.asked.push((request, mode));
        routed
    }
}

/// `value` evaluated in `scope` against [`catalogs`] and [`registry`], routed to `router`.
pub(crate) fn evaluate_routed(
    value: &Value,
    scope: &Scope<'_>,
    router: &mut Recorder,
) -> Evaluation {
    let catalogs = catalogs();
    let functions = registry();
    Evaluator::new(&catalogs, &functions).evaluate_routed(value, scope, router)
}

/// The value of an evaluation that must raise no error.
pub(crate) fn clean(evaluation: Evaluation) -> Value {
    assert_that!(evaluation.errors).is_empty();
    evaluation.value
}

/// The one error of an evaluation whose value must be `null`.
pub(crate) fn failed(evaluation: Evaluation) -> Error {
    assert_that!(evaluation.value).is_equal_to(Value::Null);
    only_error(evaluation)
}

/// The one error an evaluation raised.
pub(crate) fn only_error(evaluation: Evaluation) -> Error {
    let mut errors = evaluation.errors;
    assert_that!(errors).has_length(1);
    errors.remove(0)
}
