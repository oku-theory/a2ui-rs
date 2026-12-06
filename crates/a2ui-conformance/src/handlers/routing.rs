//! The `route_agent_function` action: calls no catalog implements go to the agent.
//!
//! A case builds catalogs, a processor and surface `main`, then runs steps against it. After a
//! step the harness evaluates every earlier binding and check again, as the node resolution of
//! a renderer does when the processor reports a change; that is a stand-in for Plan 5's
//! reactivity, and it lives in this harness only.

mod expect;

use std::sync::Arc;

use a2ui_runtime::{
    ActionScope, Error, FixedClock, MessageProcessor, Outcome, Pass, Pointer, Resolved,
};
use serde_json::{Map, Value, json};

use super::harness::{self, Declared, declare};
use super::rpc::{CLOCK_MS, agent_message, flag, mapping, sent, string};
use crate::case::Case;
use crate::keys::{assert_case_keys, assert_known_keys};
use expect::Tracked;

const CASE_KEYS: [&str; 5] = [
    "protocolVersion",
    "catalogs",
    "surface",
    "dataModel",
    "steps",
];

const CATALOG_KEYS: [&str; 3] = ["catalogId", "localFunctions", "agentFunctions"];

const FUNCTION_KEYS: [&str; 4] = [
    "args",
    "returnType",
    "requiresUserActivation",
    "allowedCallers",
];

const SURFACE_KEYS: [&str; 2] = ["catalogId", "outboundListener"];

const STEP_KEYS: [&str; 11] = [
    "evaluate",
    "as",
    "respond",
    "updateData",
    "cancelSurfaceCalls",
    "deleteSurface",
    "expectOutbound",
    "outboundInAnyOrder",
    "expectErrors",
    "expectValues",
    "expectActions",
];

/// The keys of a step that state what it must have done.
const EXPECT_KEYS: [&str; 4] = [
    "expectOutbound",
    "expectErrors",
    "expectValues",
    "expectActions",
];

/// The surface every case uses.
const SURFACE: &str = "main";

/// The component an action fires from.
const SOURCE: &str = "source";

/// What one step made the processor do.
#[derive(Default)]
pub(super) struct Effects {
    /// The `callFunction` payloads of the calls sent, in order.
    pub(super) outbound: Vec<Value>,
    /// The errors reported.
    pub(super) errors: Vec<Error>,
    /// The action bodies dispatched.
    pub(super) actions: Vec<Value>,
}

/// A processor, surface `main` on it, and the bindings and checks the case evaluates.
struct Run {
    processor: MessageProcessor,
    tracked: Vec<Tracked>,
    /// The ids of the `callAgentFunction`s sent so far, which `respond` indexes.
    calls: Vec<String>,
    /// Whether the surface still exists.
    live: bool,
    at: String,
}

/// Runs the steps of a `route_agent_function` case and compares each against its expectations.
///
/// `catalogs` hold the basic functions of `localFunctions` and, from `agentFunctions`, schema-only
/// ones; any other name is undeclared. `evaluate` runs as a `binding` (the default), a `check`, an
/// `action` (its `functionCall`) or an `event`, the last two with a user activation. Nothing
/// is kept for an action. Every message sent validates against `renderer_to_agent.json`.
pub fn run(case: &Case) -> Result<(), String> {
    assert_case_keys(case, &CASE_KEYS)?;
    let at = case.at();
    if let Some(version) = case.get("protocolVersion").and_then(Value::as_str)
        && version != "1.0"
    {
        return Err(format!(
            "{at}: only protocolVersion 1.0 runs here, got {version}"
        ));
    }
    let mut run = Run::build(case, &at)?;
    let steps = case
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{at}: `steps` must be a list"))?;
    if steps.is_empty() {
        return Err(format!("{at}: the case has no steps"));
    }
    let mut expects = false;
    for (index, step) in steps.iter().enumerate() {
        let at = format!("{at} step {index}");
        let step = mapping(step, "step", &at)?;
        assert_known_keys(step, &STEP_KEYS, &at)?;
        let effects = run.step(step, &at)?;
        expect::check(&run.tracked, &effects, step, &at)?;
        expects |= EXPECT_KEYS.iter().any(|key| step.contains_key(*key));
    }
    if !expects {
        return Err(format!("{at}: no step expects anything"));
    }
    Ok(())
}

impl Run {
    /// A run over the case's catalogs and surface.
    fn build(case: &Case, at: &str) -> Result<Self, String> {
        let catalogs = case
            .get("catalogs")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{at}: `catalogs` must be a list"))?;
        let mut built = Vec::new();
        let mut registry = harness::basic_registry(at)?;
        for entry in catalogs {
            let catalog = catalog(mapping(entry, "catalog", at)?, at)?;
            harness::bind_basic(&mut registry, &catalog, at)?;
            built.push(catalog);
        }
        let surface = match case.get("surface") {
            Some(surface) => mapping(surface, "surface", at)?.clone(),
            None => Map::new(),
        };
        assert_known_keys(&surface, &SURFACE_KEYS, at)?;
        let listener = flag(&surface, "outboundListener", true, at)?;
        let clock = Arc::new(FixedClock::new(CLOCK_MS));
        let mut processor =
            harness::processor(built, registry, clock, at)?.with_agent_routing(listener);
        let mut create = json!({"surfaceId": SURFACE});
        if let Some(id) = surface.get("catalogId") {
            create["catalogId"] = id.clone();
        }
        if let Some(model) = case.get("dataModel") {
            create["dataModel"] = model.clone();
        }
        let message = json!({"version": "1.0", "createSurface": create});
        processor
            .handle(&agent_message(&message, at)?)
            .map_err(|err| format!("{at}: surface not created: {err}"))?;
        Ok(Self {
            processor,
            tracked: Vec::new(),
            calls: Vec::new(),
            live: true,
            at: at.to_owned(),
        })
    }

    /// Runs one step, then evaluates the bindings and checks again.
    fn step(&mut self, step: &Map<String, Value>, at: &str) -> Result<Effects, String> {
        let mut effects = Effects::default();
        let mut rerun = self.live;
        if let Some(expression) = step.get("evaluate") {
            self.evaluate(expression, step, &mut effects, at)?;
        } else if let Some(answer) = step.get("respond") {
            let outcome = self.respond(mapping(answer, "respond", at)?, at)?;
            self.take(outcome, &mut effects, at)?;
        } else if let Some(update) = step.get("updateData") {
            let update = mapping(update, "updateData", at)?;
            let body = json!({"surfaceId": SURFACE, "path": update.get("path"),
                "value": update.get("value")});
            let outcome = self.handle(&json!({"version": "1.0", "updateDataModel": body}), at)?;
            self.tracked.iter_mut().for_each(Tracked::forget_reported);
            self.take(outcome, &mut effects, at)?;
        } else if step.contains_key("cancelSurfaceCalls") {
            let outcome = self.processor.cancel_surface_calls(SURFACE);
            self.take(outcome, &mut effects, at)?;
            rerun = false;
        } else if step.contains_key("deleteSurface") {
            let body = json!({"version": "1.0", "deleteSurface": {"surfaceId": SURFACE}});
            let outcome = self.handle(&body, at)?;
            self.take(outcome, &mut effects, at)?;
            self.live = false;
            rerun = false;
        } else {
            return Err(format!(
                "{at}: a step needs one of evaluate, respond, updateData, cancelSurfaceCalls or deleteSurface"
            ));
        }
        if rerun {
            self.reevaluate(&mut effects, at)?;
        }
        Ok(effects)
    }

    /// Evaluates `expression` the way the step's `as` says.
    fn evaluate(
        &mut self,
        expression: &Value,
        step: &Map<String, Value>,
        effects: &mut Effects,
        at: &str,
    ) -> Result<(), String> {
        match step.get("as").map_or(Ok("binding"), |kind| {
            kind.as_str()
                .ok_or_else(|| format!("{at}: `as` must be a string"))
        })? {
            kind @ ("binding" | "check") => {
                let resolved = self
                    .processor
                    .evaluate_reactive(SURFACE, expression, Pass::First)
                    .map_err(|err| format!("{at}: evaluation refused: {err}"))?;
                let mut tracked = Tracked::new(expression.clone(), kind == "check");
                let outcome = tracked.update(resolved);
                self.tracked.push(tracked);
                self.take(outcome, effects, at)
            }
            "action" => self.fire(json!({"functionCall": expression}), effects, at),
            "event" => self.fire(json!({"event": expression}), effects, at),
            other => Err(format!("{at}: unknown `as` '{other}'")),
        }
    }

    /// Fires `action` from a user gesture.
    fn fire(&mut self, action: Value, effects: &mut Effects, at: &str) -> Result<(), String> {
        let scope = ActionScope::new(Pointer::root(), None);
        let outcome = self
            .processor
            .gesture(SURFACE, SOURCE, &action, scope)
            .map_err(|err| format!("{at}: the action was refused: {err}"))?;
        self.take(outcome, effects, at)
    }

    /// Answers the `call`-th call sent so far.
    fn respond(&mut self, answer: &Map<String, Value>, at: &str) -> Result<Outcome, String> {
        assert_known_keys(answer, &["call", "value", "error"], at)?;
        let index = answer
            .get("call")
            .and_then(Value::as_u64)
            .and_then(|call| usize::try_from(call).ok())
            .ok_or_else(|| format!("{at}: `call` must be an index"))?;
        let id = self
            .calls
            .get(index)
            .ok_or_else(|| format!("{at}: no call {index} was sent"))?;
        let mut body = json!({"functionCallId": id});
        match (answer.get("value"), answer.get("error")) {
            (Some(value), None) => body["value"] = value.clone(),
            (None, Some(error)) => body["error"] = error.clone(),
            _ => return Err(format!("{at}: `respond` needs one of `value` and `error`")),
        }
        self.handle(
            &json!({"version": "1.0", "agentFunctionResponse": body}),
            at,
        )
    }

    /// Hands `message` to the processor.
    fn handle(&mut self, message: &Value, at: &str) -> Result<Outcome, String> {
        self.processor
            .handle(&agent_message(message, at)?)
            .map_err(|err| format!("{at}: the message was refused: {err}"))
    }

    /// Evaluates every binding and check again, as a change to the surface would.
    fn reevaluate(&mut self, effects: &mut Effects, at: &str) -> Result<(), String> {
        for index in 0..self.tracked.len() {
            let expression = self.tracked[index].expression().clone();
            let resolved: Resolved = self
                .processor
                .evaluate_reactive(SURFACE, &expression, Pass::Again)
                .map_err(|err| format!("{at}: evaluation refused: {err}"))?;
            let outcome = self.tracked[index].update(resolved);
            self.take(outcome, effects, at)?;
        }
        Ok(())
    }

    /// Sorts what `outcome` produced into `effects`, checking each message against the schema.
    fn take(&mut self, outcome: Outcome, effects: &mut Effects, at: &str) -> Result<(), String> {
        for message in sent(&outcome.outbound, at)? {
            if let Some(call) = message.get("callAgentFunction") {
                if call.get("surfaceId") != Some(&json!(SURFACE)) {
                    return Err(format!("{at}: {message} does not name surface {SURFACE}"));
                }
                let id = call
                    .get("functionCallId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("{at}: {message} has no functionCallId"))?;
                self.calls.push(id.to_owned());
                effects
                    .outbound
                    .push(call.get("callFunction").cloned().unwrap_or(Value::Null));
            } else if let Some(action) = message.get("action") {
                effects.actions.push(action.clone());
            } else {
                return Err(format!("{at}: unexpected message {message} in {}", self.at));
            }
        }
        effects.errors.extend(outcome.errors);
        Ok(())
    }
}

/// The catalog an entry of `catalogs` describes.
fn catalog(entry: &Map<String, Value>, at: &str) -> Result<a2ui_runtime::Catalog, String> {
    assert_known_keys(entry, &CATALOG_KEYS, at)?;
    let id = string(entry, "catalogId", at)?;
    let local: Vec<String> = match entry.get("localFunctions") {
        None => Vec::new(),
        Some(list) => list
            .as_array()
            .and_then(|list| {
                list.iter()
                    .map(|name| name.as_str().map(str::to_owned))
                    .collect()
            })
            .ok_or_else(|| format!("{at}: `localFunctions` must be a list of names"))?,
    };
    let mut declared: Vec<Declared> = Vec::new();
    if let Some(agent) = entry.get("agentFunctions") {
        for (name, function) in mapping(agent, "agentFunctions", at)? {
            declared.push(agent_function(name, mapping(function, name, at)?, at)?);
        }
    }
    harness::catalog_keeping(id, Some(&local), &declared, at)
}

/// The schema-only declaration of agent function `name`.
fn agent_function(name: &str, function: &Map<String, Value>, at: &str) -> Result<Declared, String> {
    assert_known_keys(function, &FUNCTION_KEYS, &format!("{at} function {name}"))?;
    let args = function
        .get("args")
        .cloned()
        .ok_or_else(|| format!("{at}: function '{name}' needs `args`"))?;
    let return_type = match function.get("returnType") {
        None => "any",
        Some(Value::String(kind)) => kind,
        Some(other) => return Err(format!("{at}: `returnType` must be a string, got {other}")),
    };
    let callers = function.get("allowedCallers").and_then(Value::as_str);
    let activation = function
        .get("requiresUserActivation")
        .and_then(Value::as_bool);
    Ok(declare(name, return_type, args, callers, activation))
}

#[cfg(test)]
#[path = "routing_tests.rs"]
mod tests;
