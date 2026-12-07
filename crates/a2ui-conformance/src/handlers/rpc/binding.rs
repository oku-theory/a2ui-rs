//! A bound value or check that asks the agent: the call it sends, the answer, and what the node holds.

use std::sync::Arc;

use a2ui_runtime::{FixedClock, MessageProcessor, Node, Outcome, Prop, ValidationRules};
use serde_json::{Map, Value, json};

use super::action::{answer, check_answer, check_sent};
use super::{CLOCK_MS, expectations, mapping, string};
use crate::case::Case;
use crate::compare::json_eq;
use crate::handlers::harness;
use crate::handlers::snapshot::{reachable, validation, validation_matches};
use crate::keys::assert_known_keys;

const EXPECT_KEYS: [&str; 6] = [
    "initialValue",
    "outboundCall",
    "resolvedValue",
    "siblings",
    "surfaceError",
    "validationResult",
];

const SCENARIO_KEYS: [&str; 7] = [
    "surfaceId",
    "catalogId",
    "component",
    "components",
    "observe",
    "inboundResponseValue",
    "inboundResponseError",
];

/// Mounts the case's components, answers the call a binding or check sends, compares the nodes.
///
/// The surface runs the basic catalog under `catalogId` with node resolution on and relaxed
/// rules, so a function the catalog does not declare falls back to the agent. `observe` names the
/// property of a component to read (the root's `text` by default). `expect.initialValue` is that
/// property before the answer and `expect.resolvedValue` after it, `expect.outboundCall` is the
/// one message the mount sends, `expect.siblings` maps component ids to the props they hold after
/// the answer, `expect.validationResult` is the first failed check of the observed component and
/// `expect.surfaceError` the one error the answer reports.
///
/// The upstream scenario keys `localFunctions` and `actionPayload`, and `expect.result` and
/// `expect.dataModel`, are not read: no vendored case uses them, so a case that does fails as an
/// unknown key.
pub fn run(case: &Case, args: &Map<String, Value>, at: &str) -> Result<(), String> {
    let expect = expectations(case, &EXPECT_KEYS, at)?;
    let scenario = args
        .get("uiBindingScenario")
        .ok_or_else(|| format!("{at}: `uiBindingScenario` is missing"))?;
    let scenario = mapping(scenario, "uiBindingScenario", at)?;
    assert_known_keys(scenario, &SCENARIO_KEYS, &format!("{at} scenario"))?;
    let surface = string(scenario, "surfaceId", at)?;
    let catalog_id = string(scenario, "catalogId", at)?;
    let components = components(scenario, at)?;
    let (observed, property) = observe(scenario, at)?;
    let (mut processor, mounted) = mount(surface, catalog_id, components, at)?;
    if !mounted.errors.is_empty() {
        let errors: Vec<String> = mounted.errors.iter().map(ToString::to_string).collect();
        return Err(format!("{at}: mounting reported {}", errors.join("; ")));
    }
    if let Some(want) = expect.get("initialValue") {
        check_value(&processor, surface, (&observed, &property), want, at)?;
    }
    let call_id = check_sent(&mounted, expect, at)?
        .ok_or_else(|| format!("{at}: mounting sent no call to answer"))?;
    let answered = answer(&mut processor, scenario, &call_id, at)?;
    check_answer(&answered, expect, &call_id, at)?;
    if let Some(want) = expect.get("resolvedValue") {
        check_value(&processor, surface, (&observed, &property), want, at)?;
    }
    check_siblings(&processor, surface, expect, at)?;
    check_validation(&processor, surface, &observed, expect, at)
}

/// The components `component` or `components` give, as a list.
fn components(scenario: &Map<String, Value>, at: &str) -> Result<Value, String> {
    match (scenario.get("component"), scenario.get("components")) {
        (Some(one), None) => Ok(json!([one])),
        (None, Some(many)) if many.is_array() => Ok(many.clone()),
        _ => Err(format!(
            "{at}: a case holds one `component` or a list of `components`"
        )),
    }
}

/// The component and property `observe` names, the root's `text` when it is absent.
fn observe(scenario: &Map<String, Value>, at: &str) -> Result<(String, String), String> {
    let Some(observe) = scenario.get("observe") else {
        return Ok(("root".to_owned(), "text".to_owned()));
    };
    let observe = mapping(observe, "observe", at)?;
    assert_known_keys(
        observe,
        &["componentId", "property"],
        &format!("{at} observe"),
    )?;
    Ok((
        string(observe, "componentId", at)?.to_owned(),
        string(observe, "property", at)?.to_owned(),
    ))
}

/// A processor with node resolution holding `surface` of `components`, and what creating it sent.
fn mount(
    surface: &str,
    catalog_id: &str,
    components: Value,
    at: &str,
) -> Result<(MessageProcessor, Outcome), String> {
    let catalog = harness::catalog(catalog_id, &[], at)?;
    let mut registry = harness::basic_registry(at)?;
    harness::bind_basic(&mut registry, &catalog, at)?;
    let clock = Arc::new(FixedClock::new(CLOCK_MS));
    // Relaxed, as the fixtures say: a function the catalog does not declare goes to the agent.
    let mut processor = harness::processor(vec![catalog], registry, clock, at)?
        .with_rules(ValidationRules::permissive())
        .with_nodes(true);
    let create = json!({"surfaceId": surface, "catalogId": catalog_id,
        "components": components, "dataModel": {}});
    let outcome = processor
        .handle_batch(&json!([{"version": "1.0", "createSurface": create}]))
        .map_err(|err| format!("{at}: surface '{surface}' not created: {err}"))?;
    Ok((processor, outcome))
}

/// The node of component `id`, or a failure.
fn node<'a>(
    processor: &'a MessageProcessor,
    surface: &str,
    id: &str,
    at: &str,
) -> Result<&'a Node, String> {
    reachable(processor, surface)
        .into_iter()
        .find(|node| node.instance_id == id)
        .ok_or_else(|| format!("{at}: component '{id}' has no node"))
}

/// The value of property `name` of `node`, which must hold a binding or a plain value.
fn prop_value(node: &Node, name: &str, at: &str) -> Result<Value, String> {
    match node.prop(name) {
        Some(Prop::Binding { value, .. } | Prop::Plain(value)) => Ok(value.clone()),
        other => Err(format!(
            "{at}: '{}' property '{name}' is {other:?}, not a value",
            node.instance_id
        )),
    }
}

/// Compares the observed property with `want`.
fn check_value(
    processor: &MessageProcessor,
    surface: &str,
    (id, property): (&str, &str),
    want: &Value,
    at: &str,
) -> Result<(), String> {
    let have = prop_value(node(processor, surface, id, at)?, property, at)?;
    if json_eq(&have, want) {
        Ok(())
    } else {
        Err(format!("{at}: {id}.{property} is {have}, expected {want}"))
    }
}

/// Compares each sibling's named props with `expect.siblings`.
fn check_siblings(
    processor: &MessageProcessor,
    surface: &str,
    expect: &Map<String, Value>,
    at: &str,
) -> Result<(), String> {
    let Some(siblings) = expect.get("siblings") else {
        return Ok(());
    };
    for (id, props) in mapping(siblings, "siblings", at)? {
        for (name, want) in mapping(props, "siblings props", at)? {
            check_value(processor, surface, (id, name), want, at)?;
        }
    }
    Ok(())
}

/// Compares the first failed check of `id` with `expect.validationResult`.
fn check_validation(
    processor: &MessageProcessor,
    surface: &str,
    id: &str,
    expect: &Map<String, Value>,
    at: &str,
) -> Result<(), String> {
    let Some(want) = expect.get("validationResult") else {
        return Ok(());
    };
    let nodes = reachable(processor, surface);
    let have = validation(&nodes, id, "validationResult")
        .ok_or_else(|| format!("{at}: component '{id}' has no node"))?;
    if validation_matches("validationResult", &have, want) {
        Ok(())
    } else {
        Err(format!("{at}: validationResult is {have}, expected {want}"))
    }
}

#[cfg(test)]
#[path = "binding_tests.rs"]
mod tests;
