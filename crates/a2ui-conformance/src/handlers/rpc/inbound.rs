//! A message from the agent: `callRendererFunction` answered, `agentFunctionResponse` ignored.

use std::sync::Arc;

use a2ui_runtime::{AgentMessage, Error, FixedClock, MessageLimits, MessageProcessor, Outcome};
use serde_json::{Map, Value, json};

use super::{CLOCK_MS, echo, expectations, flag, is_quiet, mapping, sent, string};
use crate::case::Case;
use crate::compare::{expect_error, json_eq, message_matches};
use crate::handlers::harness::{self, Declared, declare};
use crate::keys::assert_known_keys;

const EXPECT_KEYS: [&str; 2] = ["response", "error"];

const METADATA_KEYS: [&str; 3] = ["allowedCallers", "requiresUserActivation", "parameters"];

/// The id of the catalog the surface uses, and the one `basic` calls name.
const BASIC: &str = "basic";

/// The prefix of the message an unknown catalog is answered with.
const CATALOG_NOT_FOUND: &str = "Catalog not found: ";

/// Hands `args.message` to a processor and compares what it sent, or the error it raised.
///
/// The processor holds the catalog `basic` and the one the call names, each with the basic
/// functions and the ones `functionMetadata` declares, bound to the suite's implementation of
/// that name. A catalog the case expects to be "not found" is left out. `args.surfaceId`
/// creates a surface holding `dataModel`. `userActivationPresent` says whether the message
/// arrives inside a gesture. `expect.response` is the one message sent (`null`: the outcome is
/// empty), an error message matching as a substring; `expect.error` and `expectError` match the
/// error the message raised.
pub fn run(case: &Case, args: &Map<String, Value>, at: &str) -> Result<(), String> {
    let expect = expectations(case, &EXPECT_KEYS, at)?;
    let message = args
        .get("message")
        .ok_or_else(|| format!("{at}: `message` is missing"))?;
    let mut processor = build(args, message, expect, at)?;
    let activation = flag(args, "userActivationPresent", false, at)?;
    let handled = AgentMessage::from_json(message, &MessageLimits::default())
        .and_then(|message| processor.handle_with_activation(&message, activation));
    match handled {
        Err(error) => check_raised(&error, case, expect, at),
        Ok(outcome) => check_outcome(&outcome, case, expect, at),
    }
}

/// A processor over the case's catalogs, holding the surface `args.surfaceId` names, if any.
fn build(
    args: &Map<String, Value>,
    message: &Value,
    expect: &Map<String, Value>,
    at: &str,
) -> Result<MessageProcessor, String> {
    check_version(args, at)?;
    let declared = declarations(args, at)?;
    let named = named_catalog(message);
    let held = named.filter(|id| *id != BASIC && !expects_unknown(expect, id));
    let mut registry = harness::basic_registry(at)?;
    let own: &[Declared] = if held.is_none() { &declared } else { &[] };
    let basic = harness::catalog(BASIC, own, at)?;
    harness::bind_basic(&mut registry, &basic, at)?;
    echo::bind(&mut registry, &basic, own, at)?;
    let mut catalogs = vec![basic];
    if let Some(id) = held {
        let other = harness::catalog(id, &declared, at)?;
        harness::bind_basic(&mut registry, &other, at)?;
        echo::bind(&mut registry, &other, &declared, at)?;
        catalogs.push(other);
    }
    let clock = Arc::new(FixedClock::new(CLOCK_MS));
    let mut processor = harness::processor(catalogs, registry, clock, at)?;
    if args.contains_key("surfaceId") {
        let id = string(args, "surfaceId", at)?;
        let model = args.get("dataModel").cloned().unwrap_or_else(|| json!({}));
        harness::create_surface(&mut processor, (id, BASIC, &model), at)?;
    }
    Ok(processor)
}

/// Fails when `args.catalogVersion` asks for a catalog of a protocol other than 1.0.
fn check_version(args: &Map<String, Value>, at: &str) -> Result<(), String> {
    let Some(version) = args.get("catalogVersion") else {
        return Ok(());
    };
    match version.as_str() {
        Some("1.0" | "v1.0") => Ok(()),
        _ => Err(format!(
            "{at}: a catalog of protocol {version} (`{}`) cannot be built: a2ui-rs implements 1.0 only",
            args.get("catalogId").and_then(Value::as_str).unwrap_or("-")
        )),
    }
}

/// The id of the catalog the message's `callFunction` names, if it names one.
fn named_catalog(message: &Value) -> Option<&str> {
    message
        .pointer("/callRendererFunction/callFunction/catalogId")
        .and_then(Value::as_str)
}

/// Whether the case expects the call to be answered "Catalog not found" for `id`.
fn expects_unknown(expect: &Map<String, Value>, id: &str) -> bool {
    expect
        .get("response")
        .and_then(|response| response.pointer("/rendererFunctionResponse/error/message"))
        .and_then(Value::as_str)
        .is_some_and(|message| message == format!("{CATALOG_NOT_FOUND}{id}"))
}

/// The functions `args.functionMetadata` declares, as catalog declarations.
fn declarations(args: &Map<String, Value>, at: &str) -> Result<Vec<Declared>, String> {
    let Some(metadata) = args.get("functionMetadata") else {
        return Ok(Vec::new());
    };
    let metadata = mapping(metadata, "functionMetadata", at)?;
    let mut declared = Vec::new();
    for (name, entry) in metadata {
        let entry = mapping(entry, name, at)?;
        assert_known_keys(
            entry,
            &METADATA_KEYS,
            &format!("{at} functionMetadata.{name}"),
        )?;
        let callers = entry
            .get("allowedCallers")
            .map(|_| string(entry, "allowedCallers", at))
            .transpose()?;
        let activation = entry
            .get("requiresUserActivation")
            .map(|_| flag(entry, "requiresUserActivation", false, at))
            .transpose()?;
        let parameters = entry
            .get("parameters")
            .cloned()
            .unwrap_or_else(|| json!({"type": "object"}));
        declared.push(declare(name, "any", parameters, callers, activation));
    }
    Ok(declared)
}

/// Compares the error the message raised with `expect.error` and `expectError`.
fn check_raised(
    error: &Error,
    case: &Case,
    expect: &Map<String, Value>,
    at: &str,
) -> Result<(), String> {
    let wanted = [expect.get("error"), case.get("expectError")];
    if wanted.iter().all(Option::is_none) {
        return Err(format!("{at}: raised {} {error}", error.code().as_str()));
    }
    for want in wanted.into_iter().flatten() {
        expect_error(error, want, at)?;
    }
    Ok(())
}

/// Compares what the processor sent with `expect.response`.
fn check_outcome(
    outcome: &Outcome,
    case: &Case,
    expect: &Map<String, Value>,
    at: &str,
) -> Result<(), String> {
    if expect.contains_key("error") || case.get("expectError").is_some() {
        return Err(format!("{at}: expected an error, none was raised"));
    }
    let messages = sent(&outcome.outbound, at)?;
    if !outcome.settled.is_empty() || !outcome.errors.is_empty() {
        return Err(format!(
            "{at}: settled {} calls and reported {} errors, expected none",
            outcome.settled.len(),
            outcome.errors.len()
        ));
    }
    match (expect.get("response"), messages.as_slice()) {
        (None, _) => Err(format!(
            "{at}: a case needs an `expect.response` or an error"
        )),
        (Some(Value::Null), []) if is_quiet(outcome) => Ok(()),
        (Some(Value::Null), sent) => Err(format!("{at}: sent {sent:?}, expected nothing")),
        (Some(_), []) => Err(format!("{at}: nothing was sent, expected a response")),
        (Some(want), [message]) => response_matches(message, want, at),
        (Some(_), many) => Err(format!("{at}: sent {} messages, expected one", many.len())),
    }
}

/// Compares `have` with `want`, the error message of a response matching as a pattern.
fn response_matches(have: &Value, want: &Value, at: &str) -> Result<(), String> {
    let (mut have_rest, mut want_rest) = (have.clone(), want.clone());
    let pointer = "/rendererFunctionResponse/error/message";
    let messages = (
        have_rest.pointer_mut(pointer).map(Value::take),
        want_rest.pointer_mut(pointer).map(Value::take),
    );
    if !json_eq(&have_rest, &want_rest) {
        return Err(format!("{at}: sent {have}, expected {want}"));
    }
    match messages {
        (Some(Value::String(have)), Some(Value::String(want))) if message_matches(&have, &want) => {
            Ok(())
        }
        (None, None) => Ok(()),
        (have, want) => Err(format!(
            "{at}: error message {have:?} does not match {want:?}"
        )),
    }
}

#[cfg(test)]
#[path = "inbound_tests.rs"]
mod tests;
