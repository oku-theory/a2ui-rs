//! An action that falls back to the agent: the call it sends, the answer, and what it left.

use std::sync::Arc;

use a2ui_runtime::{
    ActionScope, AgentMessage, Catalog, FixedClock, FunctionRegistry, Gesture, MessageProcessor,
    Outcome, Pointer,
};
use serde_json::{Map, Value, json};

use super::{CLOCK_MS, agent_message, expectations, mapping, sent, string};
use crate::case::Case;
use crate::compare::{expect_error, json_eq};
use crate::handlers::harness::{self, Declared, declare};
use crate::keys::assert_known_keys;

const EXPECT_KEYS: [&str; 4] = ["outboundCall", "result", "dataModel", "surfaceError"];

const SCENARIO_KEYS: [&str; 6] = [
    "surfaceId",
    "catalogId",
    "localFunctions",
    "actionPayload",
    "inboundResponseValue",
    "inboundResponseError",
];

/// The component the action fires from.
const SOURCE: &str = "source";

/// What an `$outboundCallId` in an expectation stands for.
const CALL_ID: &str = "$outboundCallId";

/// Fires `actionPayload` on a surface and compares the call it sends, then the answer's effect.
///
/// The surface holds `catalogId` with the functions of `localFunctions`: each declares its
/// `returnType` and, as `effect.setData`, writes `value` at `path` when it runs. A function the
/// catalog does not declare falls back to the agent. `expect.outboundCall` is the one message
/// sent (its `functionCallId` is the processor's to choose, and `$outboundCallId` stands for it
/// elsewhere); `inboundResponseValue` or `inboundResponseError` answers it. `expect.result` is the
/// value the call settled with (a case states at least one of `result`, `dataModel` and
/// `surfaceError`), `expect.dataModel` the surface's whole model afterwards and
/// `expect.surfaceError` the one error reported.
pub fn run(case: &Case, args: &Map<String, Value>, at: &str) -> Result<(), String> {
    let expect = expectations(case, &EXPECT_KEYS, at)?;
    if !["result", "dataModel", "surfaceError"]
        .iter()
        .any(|key| expect.contains_key(*key))
    {
        return Err(format!(
            "{at}: a case needs an `expect.result`, `expect.dataModel` or `expect.surfaceError`"
        ));
    }
    let scenario = args
        .get("uiActionFallbackScenario")
        .ok_or_else(|| format!("{at}: `uiActionFallbackScenario` is missing"))?;
    let scenario = mapping(scenario, "uiActionFallbackScenario", at)?;
    assert_known_keys(scenario, &SCENARIO_KEYS, &format!("{at} scenario"))?;
    let surface = string(scenario, "surfaceId", at)?;
    let catalog_id = string(scenario, "catalogId", at)?;
    let payload = scenario
        .get("actionPayload")
        .ok_or_else(|| format!("{at}: `actionPayload` is missing"))?;
    let mut processor = build(scenario, surface, catalog_id, at)?;
    let fired = processor
        .dispatch_action(
            surface,
            SOURCE,
            payload,
            ActionScope::new(Pointer::root(), None),
            Gesture::default(),
        )
        .map_err(|err| format!("{at}: the action was refused: {err}"))?;
    if !fired.errors.is_empty() {
        return Err(format!(
            "{at}: the action reported {} errors",
            fired.errors.len()
        ));
    }
    let call_id = check_sent(&fired, expect, at)?;
    let answered = match &call_id {
        Some(id) => answer(&mut processor, scenario, id, at)?,
        None => Outcome::default(),
    };
    check_answer(&answered, expect, call_id.as_deref().unwrap_or(CALL_ID), at)?;
    check_model(&processor, surface, expect, at)
}

/// A processor holding `surface` on a catalog of `localFunctions`.
fn build(
    scenario: &Map<String, Value>,
    surface: &str,
    catalog_id: &str,
    at: &str,
) -> Result<MessageProcessor, String> {
    let locals = match scenario.get("localFunctions") {
        None => Map::new(),
        Some(value) => mapping(value, "localFunctions", at)?.clone(),
    };
    let declared: Vec<Declared> = locals
        .iter()
        .map(|(name, local)| {
            let return_type = local
                .get("returnType")
                .and_then(Value::as_str)
                .unwrap_or("any");
            declare(name, return_type, json!({"type": "object"}), None, None)
        })
        .collect();
    let catalog = harness::catalog(catalog_id, &declared, at)?;
    let mut registry = harness::basic_registry(at)?;
    harness::bind_basic(&mut registry, &catalog, at)?;
    for (name, local) in &locals {
        bind_local(&mut registry, &catalog, name, local, at)?;
    }
    let clock = Arc::new(FixedClock::new(CLOCK_MS));
    harness::processor_with_surface(
        vec![catalog],
        registry,
        clock,
        (surface, catalog_id, &json!({})),
        at,
    )
}

/// Binds `name` as the function whose `effect.setData` writes a value when it runs.
fn bind_local(
    registry: &mut FunctionRegistry,
    catalog: &Catalog,
    name: &str,
    local: &Value,
    at: &str,
) -> Result<(), String> {
    let effect = local
        .pointer("/effect/setData")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{at}: function '{name}' needs an `effect.setData`"))?;
    let path = string(effect, "path", at)?.to_owned();
    let value = effect
        .get("value")
        .cloned()
        .ok_or_else(|| format!("{at}: function '{name}' effect needs a `value`"))?;
    let returned = match local.get("returnType").and_then(Value::as_str) {
        Some("boolean") => Value::Bool(true),
        _ => Value::Null,
    };
    registry
        .register(catalog, name, move |_, context| {
            context.set_data(&path, value.clone())?;
            Ok(returned.clone())
        })
        .map_err(|err| format!("{at}: function '{name}' not bound: {err}"))
}

/// Compares the message the action sent with `expect.outboundCall`; the call's id, if one was sent.
pub(super) fn check_sent(
    fired: &Outcome,
    expect: &Map<String, Value>,
    at: &str,
) -> Result<Option<String>, String> {
    let messages = sent(&fired.outbound, at)?;
    match (expect.get("outboundCall"), messages.as_slice()) {
        (None, []) => Ok(None),
        (None, [message, ..]) => Err(format!("{at}: sent {message}, expected no `outboundCall`")),
        (Some(_), []) => Err(format!(
            "{at}: nothing was sent, expected an `outboundCall`"
        )),
        (Some(want), [message]) => {
            let mut have = message.clone();
            let id = have
                .pointer_mut("/callAgentFunction")
                .and_then(Value::as_object_mut)
                .and_then(|call| call.remove("functionCallId"))
                .and_then(|id| id.as_str().map(str::to_owned))
                .ok_or_else(|| format!("{at}: {message} is no callAgentFunction with an id"))?;
            if json_eq(&have, want) {
                Ok(Some(id))
            } else {
                Err(format!("{at}: outboundCall is {have}, expected {want}"))
            }
        }
        (Some(_), many) => Err(format!("{at}: sent {} messages, expected one", many.len())),
    }
}

/// Answers call `id` as the scenario says, and returns what the answer produced.
pub(super) fn answer(
    processor: &mut MessageProcessor,
    scenario: &Map<String, Value>,
    id: &str,
    at: &str,
) -> Result<Outcome, String> {
    let body = match (
        scenario.get("inboundResponseValue"),
        scenario.get("inboundResponseError"),
    ) {
        (Some(value), None) => json!({"functionCallId": id, "value": value}),
        (None, Some(error)) => json!({"functionCallId": id, "error": error}),
        _ => {
            return Err(format!(
                "{at}: the call needs one of `inboundResponseValue` and `inboundResponseError`"
            ));
        }
    };
    let message: AgentMessage = agent_message(
        &json!({"version": "1.0", "agentFunctionResponse": body}),
        at,
    )?;
    processor
        .handle(&message)
        .map_err(|err| format!("{at}: the answer was refused: {err}"))
}

/// Compares the call's settlement and the error it reported with the case.
pub(super) fn check_answer(
    answered: &Outcome,
    expect: &Map<String, Value>,
    call_id: &str,
    at: &str,
) -> Result<(), String> {
    match (expect.get("result"), answered.settled.as_slice()) {
        (None, _) => {}
        (Some(want), [settled]) => match &settled.result {
            Ok(value) if json_eq(value, want) => {}
            Ok(value) => return Err(format!("{at}: result is {value}, expected {want}")),
            Err(failure) => {
                return Err(format!("{at}: the call failed with {}", failure.code()));
            }
        },
        (Some(_), other) => {
            return Err(format!("{at}: {} calls settled, expected one", other.len()));
        }
    }
    match (expect.get("surfaceError"), answered.errors.as_slice()) {
        (None, []) => Ok(()),
        (None, [error, ..]) => Err(format!(
            "{at}: reported {} {error}, expected none",
            error.code().as_str()
        )),
        (Some(_), []) => Err(format!("{at}: no error was reported")),
        (Some(want), [error]) => expect_error(error, &substitute(want, call_id), at),
        (Some(_), many) => Err(format!(
            "{at}: reported {} errors, expected one",
            many.len()
        )),
    }
}

/// `value` with each `$outboundCallId` replaced by `call_id`.
fn substitute(value: &Value, call_id: &str) -> Value {
    match value {
        Value::String(text) if text == CALL_ID => Value::String(call_id.to_owned()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), substitute(item, call_id)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Compares the whole data model of `surface` with `expect.dataModel`, when the case has one.
fn check_model(
    processor: &MessageProcessor,
    surface: &str,
    expect: &Map<String, Value>,
    at: &str,
) -> Result<(), String> {
    let Some(want) = expect.get("dataModel") else {
        return Ok(());
    };
    let have = processor
        .surface(surface)
        .and_then(|surface| surface.data_model().get(&Pointer::root()))
        .ok_or_else(|| format!("{at}: surface '{surface}' has no data model"))?;
    if json_eq(have, want) {
        Ok(())
    } else {
        Err(format!("{at}: dataModel is {have}, expected {want}"))
    }
}

#[cfg(test)]
#[path = "action_tests.rs"]
mod tests;
