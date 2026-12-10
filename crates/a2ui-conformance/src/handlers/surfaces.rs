//! Expectations on the surfaces a `MessageProcessor` holds (`expect.surfaces`).

use std::collections::BTreeMap;

use a2ui_runtime::{MessageProcessor, Node, Pointer, Surface};
use serde_json::{Map, Value};

use super::snapshot;
use crate::compare::json_eq;
use crate::keys::assert_known_keys;

const SURFACE_KEYS: [&str; 9] = [
    "exists",
    "sendDataModel",
    "metadata",
    "dataModel",
    "components",
    "isValid",
    "validationErrors",
    "validationResults",
    "validationResult",
];

/// The checks of a component, by component id, as a surface expectation names them.
const VALIDATION_KEYS: [&str; 4] = [
    "isValid",
    "validationErrors",
    "validationResults",
    "validationResult",
];

/// What a surface's components are read as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// As the agent sent them, bindings unevaluated.
    Raw,
    /// As the processor's node tree resolved them: bindings evaluated, children by id.
    ///
    /// A component no node holds, because `root` does not reach it, reads as sent. One `root`
    /// reaches that no node holds, other than under an empty template, fails the check.
    Resolved,
}

/// Checks `expected`, an `expect` mapping holding `surfaces`, against `processor`.
///
/// An `expect` without a non-empty `surfaces` mapping checks nothing and fails.
/// Per surface: `exists`, `sendDataModel`, `metadata`, `dataModel` (the whole root) and
/// `components`, a list (the same count, each matched by `id`) or a map by id (the listed ids
/// only). A listed component key compares whole; an expected `null` matches an absent key.
/// `isValid`, `validationErrors`, `validationResults` and `validationResult` map a component id
/// to what its checks gave; a component without checks is valid and holds none. Any other key
/// fails. `context` names the step in failure text; `view` says how components are read.
pub fn check(
    processor: &MessageProcessor,
    expected: &Value,
    context: &str,
    view: View,
) -> Result<(), String> {
    let expected = expected
        .as_object()
        .ok_or_else(|| format!("{context}: `expect` must be a mapping"))?;
    assert_known_keys(expected, &["surfaces"], context)?;
    let surfaces = expected
        .get("surfaces")
        .and_then(Value::as_object)
        .filter(|surfaces| !surfaces.is_empty())
        .ok_or_else(|| format!("{context}: `expect` checks nothing: needs a `surfaces` mapping"))?;
    for (id, want) in surfaces {
        let here = format!("{context}: surface '{id}'");
        let want = want
            .as_object()
            .ok_or_else(|| format!("{here}: the expectation must be a mapping"))?;
        assert_known_keys(want, &SURFACE_KEYS, &here)?;
        let resolved = match view {
            View::Resolved if want.contains_key("components") => {
                let nodes = snapshot::components(processor, id);
                let lost = snapshot::dropped(processor, id, &nodes);
                if !lost.is_empty() {
                    return Err(format!(
                        "{here}: reachable from root, but resolved to no node: {}",
                        lost.join(", ")
                    ));
                }
                nodes
            }
            View::Raw | View::Resolved => BTreeMap::new(),
        };
        surface(processor, id, &resolved, want, &here)?;
    }
    Ok(())
}

fn surface(
    processor: &MessageProcessor,
    id: &str,
    resolved: &BTreeMap<String, Value>,
    want: &Map<String, Value>,
    here: &str,
) -> Result<(), String> {
    let actual = processor.surface(id);
    let exists = match want.get("exists") {
        None => true,
        Some(Value::Bool(exists)) => *exists,
        Some(other) => return Err(format!("{here}: `exists` must be a boolean, got {other}")),
    };
    let actual = match (actual, exists) {
        (Some(actual), true) => actual,
        (None, false) if want.len() == 1 => return Ok(()),
        (None, false) => return Err(format!("{here}: an absent surface has nothing to check")),
        (Some(_), false) => return Err(format!("{here}: exists, expected absent")),
        (None, true) => return Err(format!("{here}: absent, expected to exist")),
    };
    if let Some(sends) = want.get("sendDataModel") {
        let have = Value::Bool(actual.sends_data_model());
        same(&have, sends, "sendDataModel", here)?;
    }
    if let Some(metadata) = want.get("metadata") {
        let have = actual
            .metadata()
            .cloned()
            .map_or(Value::Null, Value::Object);
        same(&have, metadata, "metadata", here)?;
    }
    if let Some(model) = want.get("dataModel") {
        let have = actual
            .data_model()
            .get(&Pointer::root())
            .ok_or_else(|| format!("{here}: the data model has no root"))?;
        same(have, model, "dataModel", here)?;
    }
    match want.get("components") {
        None => Ok(()),
        Some(Value::Array(list)) => component_list(actual, resolved, list, here),
        Some(Value::Object(by_id)) => {
            for (id, fields) in by_id {
                component(actual, resolved, id, fields, here)?;
            }
            Ok(())
        }
        Some(other) => Err(format!(
            "{here}: `components` is a list or a map, got {other}"
        )),
    }?;
    if VALIDATION_KEYS.iter().any(|key| want.contains_key(*key)) {
        let nodes = snapshot::reachable(processor, id);
        for key in VALIDATION_KEYS {
            if let Some(expected) = want.get(key) {
                validation(&nodes, key, expected, here)?;
            }
        }
    }
    Ok(())
}

/// Checks `key`, a map from component id to what its checks gave, against the nodes.
fn validation(nodes: &[&Node], key: &str, expected: &Value, here: &str) -> Result<(), String> {
    let by_id = expected
        .as_object()
        .ok_or_else(|| format!("{here}: `{key}` is a map by component id, got {expected}"))?;
    for (id, want) in by_id {
        let have = snapshot::validation(nodes, id, key)
            .ok_or_else(|| format!("{here}: `{key}` of '{id}': no such node"))?;
        if !snapshot::validation_matches(key, &have, want) {
            return Err(format!("{here}: `{key}[{id}]` is {have}, expected {want}"));
        }
    }
    Ok(())
}

fn component_list(
    actual: &Surface,
    resolved: &BTreeMap<String, Value>,
    list: &[Value],
    here: &str,
) -> Result<(), String> {
    let count = actual.components().len();
    if count != list.len() {
        return Err(format!(
            "{here}: {count} components, expected {}",
            list.len()
        ));
    }
    for (index, fields) in list.iter().enumerate() {
        let id = fields
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{here}: components[{index}] needs a string `id`"))?;
        component(actual, resolved, id, fields, here)?;
    }
    Ok(())
}

fn component(
    actual: &Surface,
    resolved: &BTreeMap<String, Value>,
    id: &str,
    fields: &Value,
    here: &str,
) -> Result<(), String> {
    let fields = fields
        .as_object()
        .ok_or_else(|| format!("{here}: component '{id}' expectation must be a mapping"))?;
    let have = match resolved.get(id) {
        Some(Value::Object(node)) => node.clone(),
        _ => actual
            .unescaped_component(id)
            .ok_or_else(|| format!("{here}: no component '{id}'"))?,
    };
    for (key, want) in fields {
        let matches = match have.get(key) {
            None => want.is_null(),
            Some(value) => json_eq(value, want),
        };
        if !matches {
            let value = have.get(key).map_or("absent".to_owned(), Value::to_string);
            return Err(format!(
                "{here}: component '{id}' `{key}` is {value}, expected {want}"
            ));
        }
    }
    Ok(())
}

fn same(have: &Value, want: &Value, key: &str, here: &str) -> Result<(), String> {
    if json_eq(have, want) {
        Ok(())
    } else {
        Err(format!("{here}: `{key}` is {have}, expected {want}"))
    }
}

#[cfg(test)]
#[path = "surfaces_tests.rs"]
mod tests;
