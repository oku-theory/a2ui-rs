//! What an `invoke` step sent: the action messages and the URLs `openUrl` opened.

use std::sync::{Arc, Mutex, PoisonError};

use a2ui_catalog_basic::UrlOpener;
use a2ui_runtime::Outcome;
use serde_json::{Map, Value, json};

use crate::compare::json_eq;
use crate::keys::assert_known_keys;
use crate::outbound::validate_renderer_message;

const EVENT_KEYS: [&str; 4] = ["name", "source_component_id", "context", "metadata"];
const FUNCTION_KEYS: [&str; 2] = ["name", "args"];

/// A [`UrlOpener`] that keeps the URLs it was given, for a step to check.
#[derive(Debug, Clone, Default)]
pub struct Opened(Arc<Mutex<Vec<String>>>);

impl UrlOpener for Opened {
    fn open(&self, url: &str) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(url.to_owned());
    }
}

impl Opened {
    /// The URLs opened since the last call, as the `openUrl` calls that opened them.
    pub fn take(&self) -> Vec<Value> {
        let urls = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        urls.into_iter()
            .map(|url| json!({"name": "openUrl", "args": {"url": url}}))
            .collect()
    }
}

/// Checks the `events` and `functions` a step expects against what it sent and opened.
///
/// A step that lists none expects none: every message the outcome sent must validate against
/// `renderer_to_agent.json`, and each `action` is an event. An `invoke` step (`invoked`) sends
/// events only, so any other message it sent is refused; the other ops leave function responses and
/// agent calls to the cases that expect them.
pub fn check(
    outcome: &Outcome,
    functions: &[Value],
    expect: &Map<String, Value>,
    invoked: bool,
    at: &str,
) -> Result<(), String> {
    let mut sent = Vec::new();
    for message in &outcome.outbound {
        let json = message.to_json();
        validate_renderer_message(&json).map_err(|err| format!("{at}: {err}"))?;
        match json.get("action") {
            Some(body) => sent.push(event(body)),
            None if invoked => return Err(format!("{at}: sent {json}, which no case expects")),
            None => {}
        }
    }
    same("events", &sent, expect.get("events"), wanted_event, at)?;
    same(
        "functions",
        functions,
        expect.get("functions"),
        wanted_function,
        at,
    )
}

/// The fields of an `action` message body a case lists.
fn event(body: &Value) -> Value {
    let mut event = json!({
        "name": body["name"],
        "source_component_id": body["sourceComponentId"],
        "context": body["context"],
    });
    if let Some(metadata) = body.get("metadata") {
        event["metadata"] = metadata.clone();
    }
    event
}

/// An expected event with its defaults: an event with no `context` sent none.
fn wanted_event(entry: &Map<String, Value>, at: &str) -> Result<Value, String> {
    assert_known_keys(entry, &EVENT_KEYS, at)?;
    let mut wanted = Value::Object(entry.clone());
    if !entry.contains_key("context") {
        wanted["context"] = json!({});
    }
    Ok(wanted)
}

/// An expected function call: only `openUrl` is observable, through [`Opened`].
fn wanted_function(entry: &Map<String, Value>, at: &str) -> Result<Value, String> {
    assert_known_keys(entry, &FUNCTION_KEYS, at)?;
    if entry.get("name").and_then(Value::as_str) != Some("openUrl") {
        return Err(format!(
            "{at}: the harness observes only `openUrl` calls, not {:?}",
            entry.get("name")
        ));
    }
    Ok(Value::Object(entry.clone()))
}

/// Fails unless `actual` and the list `expected` holds (empty when absent) are the same, in order.
fn same(
    what: &str,
    actual: &[Value],
    expected: Option<&Value>,
    wanted: fn(&Map<String, Value>, &str) -> Result<Value, String>,
    at: &str,
) -> Result<(), String> {
    let list = match expected {
        None => &Vec::new(),
        Some(list) => list
            .as_array()
            .ok_or_else(|| format!("{at}: `{what}` must be a list"))?,
    };
    let wanted = list
        .iter()
        .map(|entry| {
            let entry = entry
                .as_object()
                .ok_or_else(|| format!("{at}: an entry of `{what}` is a mapping"))?;
            wanted(entry, at)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (actual, wanted) = (Value::Array(actual.to_vec()), Value::Array(wanted));
    if json_eq(&actual, &wanted) {
        Ok(())
    } else {
        Err(format!("{at}: {what} are {actual}, expected {wanted}"))
    }
}

#[cfg(test)]
#[path = "dispatch_tests.rs"]
mod tests;
