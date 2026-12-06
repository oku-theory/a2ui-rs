//! The `handle_rpc` action: the calls the agent makes of the renderer, and the renderer of the agent.

mod action;
mod calls;
mod echo;
mod inbound;

use a2ui_runtime::{AgentMessage, MessageLimits, Outcome, RendererMessage};
use serde_json::{Map, Value};

use crate::case::Case;
use crate::keys::{assert_case_keys, assert_known_keys};
use crate::outbound::validate_renderer_message;

const RUN_KEYS: [&str; 4] = ["catalog", "args", "expect", "expectError"];

/// The scenario keys of `args`: a case names exactly one.
const SCENARIOS: [&str; 4] = [
    "message",
    "outboundCall",
    "uiActionFallbackScenario",
    "uiBindingScenario",
];

/// The `args` keys of an inbound `message` scenario.
const MESSAGE_KEYS: [&str; 7] = [
    "message",
    "dataModel",
    "functionMetadata",
    "userActivationPresent",
    "catalogId",
    "catalogVersion",
    "surfaceId",
];

/// The `args` keys of an `outboundCall` scenario.
const CALL_KEYS: [&str; 9] = [
    "lateInboundResponse",
    "outboundCall",
    "secondOutboundCall",
    "inboundResponse",
    "afterCall",
    "outboundListener",
    "surfaceId",
    "dataModel",
    "catalogId",
];

/// The `args` keys of a `uiActionFallbackScenario` scenario.
const ACTION_KEYS: [&str; 1] = ["uiActionFallbackScenario"];

/// The time the harness clock shows, in milliseconds since the epoch.
pub(super) const CLOCK_MS: u64 = 1_000;

/// Runs a `handle_rpc` case: one scenario on a processor built from the case.
///
/// `message` hands the agent's message to the processor (`callRendererFunction` answered from
/// `functionMetadata`, an `agentFunctionResponse` ignored when no call waits); `outboundCall`
/// sends the agent a call, then answers, times out, cancels or disposes it;
/// `uiActionFallbackScenario` fires an action that falls back to the agent. `uiBindingScenario`
/// needs node resolution and is skipped in `skips.toml`: it fails here. Every message the
/// processor sends validates against upstream's `renderer_to_agent.json`.
pub fn run(case: &Case) -> Result<(), String> {
    assert_case_keys(case, &RUN_KEYS)?;
    let at = case.at();
    check_catalog(case, &at)?;
    let args = case
        .get("args")
        .ok_or_else(|| format!("{at}: a case needs `args`"))?;
    let args = mapping(args, "args", &at)?;
    let named: Vec<&str> = SCENARIOS
        .into_iter()
        .filter(|key| args.contains_key(*key))
        .collect();
    match named.as_slice() {
        ["message"] => {
            assert_known_keys(args, &MESSAGE_KEYS, &at)?;
            inbound::run(case, args, &at)
        }
        ["outboundCall"] => {
            assert_known_keys(args, &CALL_KEYS, &at)?;
            calls::run(case, args, &at)
        }
        ["uiActionFallbackScenario"] => {
            assert_known_keys(args, &ACTION_KEYS, &at)?;
            action::run(case, args, &at)
        }
        ["uiBindingScenario"] => Err(format!(
            "{at}: `uiBindingScenario` needs node resolution (t-1689): skip it in skips.toml"
        )),
        _ => Err(format!(
            "{at}: a case holds exactly one of {SCENARIOS:?}, got {named:?}"
        )),
    }
}

/// Fails unless the case's `catalog` declares protocol version 1.0 and nothing else.
fn check_catalog(case: &Case, at: &str) -> Result<(), String> {
    let Some(catalog) = case.get("catalog") else {
        return Ok(());
    };
    let catalog = mapping(catalog, "catalog", at)?;
    assert_known_keys(catalog, &["protocolVersion"], at)?;
    match catalog.get("protocolVersion").and_then(Value::as_str) {
        Some("1.0") | None => Ok(()),
        Some(other) => Err(format!(
            "{at}: only protocolVersion 1.0 runs here, got {other}"
        )),
    }
}

/// `value` as a mapping, or a failure naming `what`.
pub(super) fn mapping<'a>(
    value: &'a Value,
    what: &str,
    at: &str,
) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{at}: `{what}` must be a mapping, got {value}"))
}

/// The string under `key` of `map`, or a failure.
pub(super) fn string<'a>(
    map: &'a Map<String, Value>,
    key: &str,
    at: &str,
) -> Result<&'a str, String> {
    match map.get(key) {
        Some(Value::String(text)) => Ok(text),
        Some(other) => Err(format!("{at}: `{key}` must be a string, got {other}")),
        None => Err(format!("{at}: `{key}` is missing")),
    }
}

/// The boolean under `key` of `map`, or `default` when it has none.
pub(super) fn flag(
    map: &Map<String, Value>,
    key: &str,
    default: bool,
    at: &str,
) -> Result<bool, String> {
    match map.get(key) {
        None => Ok(default),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(other) => Err(format!("{at}: `{key}` must be a boolean, got {other}")),
    }
}

/// The case's `expect` mapping, its keys limited to `allowed`; an empty one when it has none.
fn expectations<'a>(
    case: &'a Case,
    allowed: &[&str],
    at: &str,
) -> Result<&'a Map<String, Value>, String> {
    static NONE: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);
    let Some(expect) = case.get("expect") else {
        return Ok(&NONE);
    };
    let expect = mapping(expect, "expect", at)?;
    assert_known_keys(expect, allowed, &format!("{at} expect"))?;
    Ok(expect)
}

/// The agent message `value` reads as.
pub(super) fn agent_message(value: &Value, at: &str) -> Result<AgentMessage, String> {
    AgentMessage::from_json(value, &MessageLimits::default())
        .map_err(|err| format!("{at}: message not read: {err}"))
}

/// Each message `outbound` holds as JSON, after checking it against the renderer schema.
pub(super) fn sent(outbound: &[RendererMessage], at: &str) -> Result<Vec<Value>, String> {
    outbound
        .iter()
        .map(|message| {
            let json = message.to_json();
            validate_renderer_message(&json).map_err(|err| format!("{at}: {err}"))?;
            Ok(json)
        })
        .collect()
}

/// Whether `outcome` sent, settled and reported nothing.
fn is_quiet(outcome: &Outcome) -> bool {
    outcome.outbound.is_empty() && outcome.settled.is_empty() && outcome.errors.is_empty()
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
