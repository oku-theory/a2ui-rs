//! The `dispatch_action` action: an action fired on a surface, and what it sent or changed.

use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use a2ui_catalog_basic::{BasicOptions, CATALOG_ID};
use a2ui_runtime::{
    ActionScope, Catalog, CatalogSet, DataModel, Derivation, DeriveEntry, Error, FixedClock,
    FunctionRegistry, Gesture, MessageProcessor, Outcome, Pointer,
};
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::case::Case;
use crate::compare::{expect_error, json_eq};
use crate::keys::{assert_case_keys, assert_known_keys};
use crate::outbound::validate_renderer_message;

const RUN_KEYS: [&str; 11] = [
    "protocolVersion",
    "surfaceId",
    "sourceComponentId",
    "scope",
    "dataModel",
    "userActivation",
    "metadata",
    "actionPayload",
    "expectDispatched",
    "expectDataModel",
    "expectError",
];

const DISPATCHED_KEYS: [&str; 7] = [
    "name",
    "surfaceId",
    "sourceComponentId",
    "context",
    "userMessage",
    "timestampIso8601",
    "metadata",
];

/// The surface a case fires on when it names none.
const DEFAULT_SURFACE: &str = "main";

/// The component a case fires from when it names none.
const DEFAULT_SOURCE: &str = "source";

/// The time the harness clock shows, in milliseconds since the epoch.
const CLOCK_MS: u64 = 1_000;

static TIMESTAMP: LazyLock<Result<Regex, regex::Error>> =
    LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z$"));

/// The test functions the suite calls besides the basic catalog's, as catalog declarations.
fn test_functions() -> [(&'static str, Value); 2] {
    let declare = |name: &str, args: Value| {
        json!({
            "type": "object",
            "returnType": "void",
            "properties": {"@call": {"const": name}, "args": args},
            "required": ["@call", "args"],
        })
    };
    [
        (
            "incrementCounter",
            declare(
                "incrementCounter",
                json!({
                    "type": "object",
                    "properties": {"path": {"type": "string"}, "step": {"type": "number"}},
                    "required": ["path", "step"],
                }),
            ),
        ),
        (
            "failingAction",
            declare("failingAction", json!({"type": "object"})),
        ),
    ]
}

/// Runs a `dispatch_action` case against a fresh surface.
///
/// The case's processor holds the basic catalog plus the suite's test functions:
/// `incrementCounter` (adds `step` to the number at `path`), `failingAction` (always fails)
/// and the basic `openUrl` with a no-op opener. Surface `surfaceId` (default `main`) starts
/// with `dataModel` and a fixed clock. `scope` sets the base path of relative bindings, and
/// the template index is the last number in it. `userActivation` (default false) and
/// `metadata.extensions` shape the gesture. `expectDispatched` (absent means `null`) lists the
/// keys of the one `action` message to compare, `null` meaning none was sent;
/// `timestampIso8601: true` checks the timestamp's format only. `expectDataModel` is compared
/// whole. `expectError` matches the error `dispatch_action` returned or the first one it
/// reported; an error nobody expected fails. Every message sent validates against upstream's
/// `renderer_to_agent.json`.
pub fn run(case: &Case) -> Result<(), String> {
    assert_case_keys(case, &RUN_KEYS)?;
    let at = case.at();
    let version = text(case, "protocolVersion", "1.0", &at)?;
    if version != "1.0" {
        return Err(format!(
            "{at}: only protocolVersion 1.0 runs here, got {version}"
        ));
    }
    let payload = case
        .get("actionPayload")
        .ok_or_else(|| format!("{at}: a case needs an `actionPayload`"))?;
    let surface = text(case, "surfaceId", DEFAULT_SURFACE, &at)?;
    let source = text(case, "sourceComponentId", DEFAULT_SOURCE, &at)?;
    let model = case.get("dataModel").cloned().unwrap_or_else(|| json!({}));
    let mut processor = processor(&surface, &model, &at)?;
    let result = processor.dispatch_action(
        &surface,
        &source,
        payload,
        scope(case, &at)?,
        gesture(case, &at)?,
    );
    let outcome = check_error(result, case, &at)?;
    check_dispatched(&outcome, case, &at)?;
    check_data_model(&processor, &surface, case, &at)
}

/// The string under `key`, or `default` when the case has none.
fn text(case: &Case, key: &str, default: &str, at: &str) -> Result<String, String> {
    match case.get(key) {
        None => Ok(default.to_owned()),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(other) => Err(format!("{at}: `{key}` must be a string, got {other}")),
    }
}

/// Where the component sits: `scope` as the base path, and its last number as the index.
fn scope(case: &Case, at: &str) -> Result<ActionScope, String> {
    let scope = text(case, "scope", "/", at)?;
    let base = Pointer::parse(&scope).map_err(|err| format!("{at}: `scope`: {err}"))?;
    let index = scope
        .rsplit('/')
        .find(|token| !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|token| token.parse().ok());
    Ok(ActionScope::new(base, index))
}

/// How the action fires: `userActivation` and `metadata.extensions`.
fn gesture(case: &Case, at: &str) -> Result<Gesture, String> {
    let mut gesture = Gesture::default();
    match case.get("userActivation") {
        None | Some(Value::Bool(false)) => {}
        Some(Value::Bool(true)) => gesture = gesture.active(),
        Some(other) => return Err(format!("{at}: `userActivation` must be a boolean: {other}")),
    }
    let Some(metadata) = case.get("metadata") else {
        return Ok(gesture);
    };
    let metadata = metadata
        .as_object()
        .ok_or_else(|| format!("{at}: `metadata` must be a mapping"))?;
    assert_known_keys(metadata, &["extensions"], at)?;
    match metadata.get("extensions") {
        None => Ok(gesture),
        Some(Value::Object(extensions)) => Ok(gesture.with_extensions(extensions.clone())),
        Some(_) => Err(format!("{at}: `metadata.extensions` must be a mapping")),
    }
}

/// A processor over the suite's catalog, with `surface` created on `model`.
fn processor(surface: &str, model: &Value, at: &str) -> Result<MessageProcessor, String> {
    let basic =
        a2ui_catalog_basic::catalog().map_err(|err| format!("{at}: basic catalog: {err}"))?;
    let mut entries: Vec<DeriveEntry> = basic
        .functions()
        .map(|function| DeriveEntry::Keep(function.name().to_owned()))
        .collect();
    entries.extend(
        test_functions()
            .into_iter()
            .map(|(name, schema)| DeriveEntry::Define(name.to_owned(), schema)),
    );
    let catalog = basic
        .derive(&Derivation::new(CATALOG_ID).functions(entries))
        .map_err(|err| format!("{at}: test catalog: {err}"))?;
    let mut registry = FunctionRegistry::new();
    a2ui_catalog_basic::functions(&mut registry, BasicOptions::default())
        .map_err(|err| format!("{at}: basic functions not registered: {err}"))?;
    register_test_functions(&mut registry, &catalog, model, at)?;
    let mut set = CatalogSet::new();
    set.insert(catalog)
        .map_err(|err| format!("{at}: test catalog not registered: {err}"))?;
    let mut processor =
        MessageProcessor::new(set, Arc::new(FixedClock::new(CLOCK_MS))).with_functions(registry);
    let create = json!({"surfaceId": surface, "catalogId": CATALOG_ID, "dataModel": model});
    processor
        .handle_batch(&json!([{"version": "1.0", "createSurface": create}]))
        .map_err(|err| format!("{at}: surface not created: {err}"))?;
    Ok(processor)
}

/// Binds `incrementCounter` and `failingAction` in `registry`.
///
/// A function cannot read the data model, so `incrementCounter` keeps a copy of `model` and
/// adds `step` to the number it holds at `path`.
fn register_test_functions(
    registry: &mut FunctionRegistry,
    catalog: &Catalog,
    model: &Value,
    at: &str,
) -> Result<(), String> {
    let copy = Mutex::new(DataModel::new(model.clone()));
    registry
        .register(catalog, "incrementCounter", move |args, context| {
            let bad = |what: &str| Error::function("incrementCounter", what);
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("`path` must be a string"))?;
            let step = args
                .get("step")
                .and_then(Value::as_f64)
                .ok_or_else(|| bad("`step` must be a number"))?;
            let pointer = Pointer::parse(path)?;
            let mut model = copy.lock().unwrap_or_else(PoisonError::into_inner);
            let current = match model.get(&pointer) {
                None => 0.0,
                Some(value) => value
                    .as_f64()
                    .ok_or_else(|| bad("the value at `path` must be a number"))?,
            };
            let next = json!(current + step);
            model.set(&pointer, next.clone())?;
            context.set_data(path, next)?;
            Ok(Value::Null)
        })
        .and_then(|()| {
            registry.register(catalog, "failingAction", |_, _| {
                Err(Error::function(
                    "failingAction",
                    "the test function always fails",
                ))
            })
        })
        .map_err(|err| format!("{at}: test functions not registered: {err}"))
}

/// Compares the result of the dispatch with `expectError`, and returns its outcome.
///
/// A refused dispatch (`Err`) has no outcome; an empty one stands for it.
fn check_error(result: Result<Outcome, Error>, case: &Case, at: &str) -> Result<Outcome, String> {
    let wanted = case.get("expectError");
    let (outcome, raised) = match result {
        Ok(mut outcome) => {
            if outcome.errors.len() > 1 {
                let count = outcome.errors.len();
                return Err(format!(
                    "{at}: reported {count} errors, expected at most one"
                ));
            }
            let first = outcome.errors.pop();
            (outcome, first)
        }
        Err(error) => (Outcome::default(), Some(error)),
    };
    match (raised, wanted) {
        (Some(error), Some(wanted)) => expect_error(&error, wanted, at)?,
        (Some(error), None) => {
            return Err(format!("{at}: raised {} {error}", error.code().as_str()));
        }
        (None, Some(_)) => return Err(format!("{at}: expected an error, none was raised")),
        (None, None) => {}
    }
    Ok(outcome)
}

/// Compares the `action` message sent with `expectDispatched`; absent means none was sent.
fn check_dispatched(outcome: &Outcome, case: &Case, at: &str) -> Result<(), String> {
    let mut actions = Vec::new();
    for message in &outcome.outbound {
        let json = message.to_json();
        validate_renderer_message(&json).map_err(|err| format!("{at}: {err}"))?;
        match json.get("action") {
            Some(action) => actions.push(action.clone()),
            None => return Err(format!("{at}: sent {json}, which no case expects")),
        }
    }
    match (case.get("expectDispatched"), actions.as_slice()) {
        (None | Some(Value::Null), []) => Ok(()),
        (None | Some(Value::Null), [sent, ..]) => {
            Err(format!("{at}: sent the action {sent}, expected none"))
        }
        (Some(_), []) => Err(format!("{at}: no action was sent, expected one")),
        (Some(Value::Object(wanted)), [sent]) => dispatched(sent, wanted, at),
        (Some(Value::Object(_)), many) => {
            Err(format!("{at}: sent {} actions, expected one", many.len()))
        }
        (Some(other), _) => Err(format!(
            "{at}: `expectDispatched` must be a mapping: {other}"
        )),
    }
}

/// Compares each key `wanted` lists with the `action` body `sent`.
fn dispatched(sent: &Value, wanted: &Map<String, Value>, at: &str) -> Result<(), String> {
    assert_known_keys(wanted, &DISPATCHED_KEYS, &format!("{at} expectDispatched"))?;
    for (key, want) in wanted {
        if key == "timestampIso8601" {
            timestamp(sent, want, at)?;
            continue;
        }
        let matches = match sent.get(key) {
            None => want.is_null(),
            Some(have) => json_eq(have, want),
        };
        if !matches {
            let have = sent.get(key).map_or("absent".to_owned(), Value::to_string);
            return Err(format!("{at}: `{key}` is {have}, expected {want}"));
        }
    }
    Ok(())
}

/// Checks the format of the action's `timestamp` when `want` is `true`.
fn timestamp(sent: &Value, want: &Value, at: &str) -> Result<(), String> {
    match want {
        Value::Bool(false) => Ok(()),
        Value::Bool(true) => {
            let regex = TIMESTAMP
                .as_ref()
                .map_err(|err| format!("{at}: timestamp pattern: {err}"))?;
            match sent.get("timestamp").and_then(Value::as_str) {
                Some(text) if regex.is_match(text) => Ok(()),
                other => Err(format!(
                    "{at}: `timestamp` {other:?} is not an ISO 8601 UTC time"
                )),
            }
        }
        other => Err(format!(
            "{at}: `timestampIso8601` must be a boolean: {other}"
        )),
    }
}

/// Compares the root of `surface`'s data model with `expectDataModel`, when the case has one.
fn check_data_model(
    processor: &MessageProcessor,
    surface: &str,
    case: &Case,
    at: &str,
) -> Result<(), String> {
    let Some(wanted) = case.get("expectDataModel") else {
        return Ok(());
    };
    let have = processor
        .surface(surface)
        .and_then(|surface| surface.data_model().get(&Pointer::root()))
        .ok_or_else(|| format!("{at}: surface '{surface}' has no data model"))?;
    if json_eq(have, wanted) {
        Ok(())
    } else {
        Err(format!(
            "{at}: expectDataModel: the model is {have}, expected {wanted}"
        ))
    }
}

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
