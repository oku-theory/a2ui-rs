//! A processor serving surfaces and callable functions, shared by the call and settlement tests.

use std::sync::Arc;

use serde_json::{Value, json};
use speculoos::prelude::*;

use super::{MessageProcessor, Outcome};
use crate::catalog::test_support::{load, v10};
use crate::evaluate::test_support::{bind, declaring};
use crate::{
    AgentMessage, Catalog, CatalogSet, Error, FixedClock, FunctionRegistry, MessageLimits,
};

/// A processor, and the clock it reads, which a test moves.
pub(crate) struct Host {
    pub(crate) processor: MessageProcessor,
    pub(crate) clock: Arc<FixedClock>,
}

/// A function declaration the agent may call as well as the renderer.
fn open_to_agents() -> Value {
    json!({"type": "object", "allowedCallers": "rendererOrAgent"})
}

/// Catalog `f`: `ping` (gives `null`), `boom` (fails), `spoil` (writes `/n`, then fails),
/// and `typed` (its `n` argument is an integer and required, `m` defaults to 5, and it
/// gives its arguments).
fn functions_catalog() -> Catalog {
    let typed = json!({"type": "object", "allowedCallers": "rendererOrAgent", "properties": {
        "@call": {"const": "typed"},
        "args": {"type": "object", "properties": {
            "n": {"type": "integer"}, "m": {"type": "integer", "default": 5}
        }, "required": ["n"]}
    }, "required": ["@call", "args"]});
    load(v10(json!({"catalogId": "f", "functions": {
        "ping": open_to_agents(), "boom": open_to_agents(), "spoil": open_to_agents(),
        "typed": typed
    }})))
    .unwrap()
}

/// Catalog `id` whose functions the renderer and the agent may both call.
///
/// `secret` is agent-only, `lookup` has no implementation and `open` is renderer-only and needs a user activation.
fn callable(id: &str) -> Catalog {
    load(v10(callable_document(id))).unwrap()
}

/// The document of [`callable`] `id`.
fn callable_document(id: &str) -> Value {
    let both = open_to_agents();
    let lookup = json!({"type": "object", "allowedCallers": "rendererOrAgent", "properties": {
        "@call": {"const": "lookup"},
        "args": {"type": "object", "properties": {
            "q": {"type": "string"}, "n": {"type": "integer", "default": 5}
        }, "required": ["q"], "additionalProperties": false}
    }, "required": ["@call", "args"]});
    json!({"catalogId": id, "functions": {
        "echo": both, "site": both, "fmt": both, "store": both, "lookup": lookup,
        "ghost": both, "secret": {"type": "object", "allowedCallers": "agentOnly"},
        "open": {"type": "object", "requiresUserActivation": true}
    }})
}

/// A processor over catalogs `c` and `d` (every function callable by the agent), `e` (`echo` is
/// renderer-only), `f` and `patched` (protocol 1.0.1), with surface `main` on `c` and `other` on
/// `d`.
///
/// `main` holds `{"name": "Ada", "n": 3}`.
pub(crate) fn host() -> Host {
    let clock = Arc::new(FixedClock::new(1_000));
    let mut set = CatalogSet::new();
    let mut functions = FunctionRegistry::new();
    for id in ["c", "d"] {
        let catalog = callable(id);
        bind(&mut functions, &catalog);
        set.insert(catalog).unwrap();
    }
    let renderer_only = declaring("e", "rendererOnly");
    bind(&mut functions, &renderer_only);
    set.insert(renderer_only).unwrap();
    let catalog = functions_catalog();
    functions
        .register(&catalog, "ping", |_, _| Ok(Value::Null))
        .unwrap();
    functions
        .register(&catalog, "boom", |_, _| {
            Err(Error::function("boom", "private detail"))
        })
        .unwrap();
    functions
        .register(&catalog, "spoil", |_, context| {
            context.set_data("/n", json!(99))?;
            Err(Error::function("spoil", "private detail"))
        })
        .unwrap();
    functions
        .register(&catalog, "typed", |args, _| {
            Ok(Value::Object(
                args.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            ))
        })
        .unwrap();
    set.insert(catalog).unwrap();
    let document = callable_document("patched");
    let patched = Catalog::from_json(&document, None, Some("1.0.1")).unwrap();
    bind(&mut functions, &patched);
    set.insert(patched).unwrap();
    let clock_handle: Arc<dyn crate::Clock> = clock.clone();
    let mut processor = MessageProcessor::new(set, clock_handle).with_functions(functions);
    for body in [
        json!({"surfaceId": "main", "catalogId": "c", "dataModel": {"name": "Ada", "n": 3}}),
        json!({"surfaceId": "other", "catalogId": "d"}),
    ] {
        processor
            .handle(&message(json!({"version": "1.0", "createSurface": body})))
            .unwrap();
    }
    Host { processor, clock }
}

/// The message `value` reads as.
pub(crate) fn message(value: Value) -> AgentMessage {
    AgentMessage::from_json(&value, &MessageLimits::default()).unwrap()
}

/// A `callRendererFunction` with id `id` for `call`, on `surface` when given.
pub(crate) fn call_message(id: &str, surface: Option<&str>, call: Value) -> AgentMessage {
    let mut body = json!({"functionCallId": id, "callFunction": call});
    if let Some(surface) = surface {
        body["surfaceId"] = json!(surface);
    }
    message(json!({"version": "1.0", "callRendererFunction": body}))
}

/// An `agentFunctionResponse` for call `id` giving `value`.
pub(crate) fn answer(id: &str, value: Value) -> AgentMessage {
    message(json!({"version": "1.0",
        "agentFunctionResponse": {"functionCallId": id, "value": value}}))
}

/// An `agentFunctionResponse` for call `id` failing with `code` and `message`.
pub(crate) fn failure(id: &str, code: &str, text: &str) -> AgentMessage {
    message(json!({"version": "1.0", "agentFunctionResponse": {
        "functionCallId": id, "error": {"code": code, "message": text}}}))
}

/// The wire JSON of every message `outcome` sends.
pub(crate) fn sent(outcome: &Outcome) -> Vec<Value> {
    outcome.outbound.iter().map(|m| m.to_json()).collect()
}

/// The body of the one `rendererFunctionResponse` `outcome` sends, and nothing else.
pub(crate) fn only_response(outcome: &Outcome) -> Value {
    let messages = sent(outcome);
    assert_that!(messages).has_length(1);
    assert_that!(outcome.settled).is_empty();
    assert_that!(outcome.errors).is_empty();
    messages[0]["rendererFunctionResponse"].clone()
}

/// A call to `echo` of catalog `c` with `value`.
pub(crate) fn echo(value: Value) -> Value {
    json!({"@call": "echo", "catalogId": "c", "args": {"value": value}})
}

/// A call to the unimplemented `lookup` of catalog `c`, asking for `q`; nothing runs it locally.
pub(crate) fn lookup(q: &str) -> Value {
    json!({"@call": "lookup", "catalogId": "c", "args": {"q": q}})
}
