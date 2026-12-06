//! The upgrade of a v0.9.1 `resolve_nodes` case to v1.0.
//!
//! Upstream's node cases run on the v0.9.1 basic catalog, which a2ui-rs does not implement. A
//! derived copy runs the same steps and expectations on the v1.0 basic catalog: the fixture
//! names that catalog, a binding `{path: x}` becomes `{"@path": x}` and a message's version
//! becomes `1.0`. The v0.9.1 component shapes the cases use (child lists, `{componentId, path}`
//! templates, tab items) are v1.0's; an action's `functionCall` names its function under `@call`
//! in v1.0, where v0.9.1 wrote `call`, so that key is renamed.
//!
//! Only an action's `functionCall` is upgraded: a dynamic function call elsewhere (a `{call: ..}`
//! value in a property, or one nested in `args`) keeps `call` and fails loudly on the v1.0 copy.
//!
//! The rewrite holds for the cases upstream has, and refuses what it does not handle: a
//! `createSurface` message (its catalog id is v0.9.1's) is an error. A literal object with a
//! `path` key alone, among the components, would be taken for a binding; no case has one.

use serde_json::{Map, Value};

/// The fixture catalog a derived copy names, relative to `conformance/`.
const CATALOG: &str = "../catalogs/basic/v1/catalog.json";

/// Upgrades the fixture document `fixture`: its catalog and its components.
pub fn fixture(fixture: &mut Map<String, Value>) {
    fixture.insert("catalog".to_owned(), Value::String(CATALOG.to_owned()));
    if let Some(components) = fixture.get_mut("components") {
        bindings(components);
    }
}

/// Upgrades one step in place: the components of `update_components` and the messages of
/// `process_messages`; a `createSurface` message is refused.
pub fn step(step: &mut Map<String, Value>) -> Result<(), String> {
    if let Some(components) = step.get_mut("components") {
        bindings(components);
    }
    if let Some(Value::Array(messages)) = step.get_mut("messages") {
        messages.iter_mut().try_for_each(message)?;
    }
    Ok(())
}

/// Upgrades a wire message: its version and the components it carries.
fn message(message: &mut Value) -> Result<(), String> {
    let Value::Object(message) = message else {
        return Ok(());
    };
    if message.contains_key("createSurface") {
        return Err("the upgrade does not handle a createSurface message".to_owned());
    }
    message.insert("version".to_owned(), Value::String("1.0".to_owned()));
    for body in message.values_mut() {
        if let Some(components) = body.get_mut("components") {
            bindings(components);
        }
    }
    Ok(())
}

/// Rewrites every `{path: x}` under `value` to `{"@path": x}` and every `functionCall`'s `call`
/// to `@call`.
fn bindings(value: &mut Value) {
    match value {
        Value::Object(map) if map.len() == 1 && map.get("path").is_some_and(Value::is_string) => {
            if let Some(path) = map.remove("path") {
                map.insert("@path".to_owned(), path);
            }
        }
        Value::Object(map) => {
            if let Some(Value::Object(call)) = map.get_mut("functionCall")
                && let Some(name) = call.remove("call")
            {
                call.insert("@call".to_owned(), name);
            }
            map.values_mut().for_each(bindings);
        }
        Value::Array(items) => items.iter_mut().for_each(bindings),
        _ => {}
    }
}

#[cfg(test)]
#[path = "upgrade_tests.rs"]
mod tests;
