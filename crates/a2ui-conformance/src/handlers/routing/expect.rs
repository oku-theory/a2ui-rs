//! What a step must have done: the calls it sent, the errors it reported, the values it left.

use a2ui_runtime::{Outcome, Resolved};
use serde_json::{Map, Value};

use super::Effects;
use crate::compare::{expect_error, json_eq};
use crate::handlers::rpc::{flag, mapping};

/// A binding or check the case evaluated, and what it is worth now.
pub(super) struct Tracked {
    expression: Value,
    check: bool,
    value: Value,
    pending: bool,
    /// The errors already reported for it, so evaluating again does not count them twice.
    reported: Vec<String>,
}

impl Tracked {
    /// A binding, or a check when `check`, of `expression`, not yet evaluated.
    pub(super) fn new(expression: Value, check: bool) -> Self {
        Self {
            expression,
            check,
            value: Value::Null,
            pending: false,
            reported: Vec::new(),
        }
    }

    /// The value to evaluate.
    pub(super) fn expression(&self) -> &Value {
        &self.expression
    }

    /// Forgets the errors reported so far: the data they read changed, so a recurrence is new.
    pub(super) fn forget_reported(&mut self) {
        self.reported.clear();
    }

    /// Takes what an evaluation gave; a local error that recurs on every re-evaluation counts once
    /// until [`Tracked::forget_reported`].
    ///
    /// A failed agent call is already reported once by the runtime (`Pass::Again` adds none);
    /// only errors a local evaluation produces afresh each pass are folded here.
    pub(super) fn update(&mut self, resolved: Resolved) -> Outcome {
        self.value = resolved.value;
        self.pending = resolved.pending;
        let mut outcome = resolved.outcome;
        outcome.errors.retain(|error| {
            let text = error.to_string();
            let fresh = !self.reported.contains(&text);
            if fresh {
                self.reported.push(text);
            }
            fresh
        });
        outcome
    }

    /// What `expectValues` compares: the value, or whether the check passes.
    fn current(&self) -> Value {
        if !self.check {
            return self.value.clone();
        }
        let passes = self.pending
            || match &self.value {
                Value::Bool(passes) => *passes,
                Value::Object(result) => result.get("valid") == Some(&Value::Bool(true)),
                _ => false,
            };
        Value::Bool(passes)
    }
}

/// Fails unless `effects` and `tracked` are what `step` expects.
///
/// A step that states no `expectOutbound`, `expectErrors` or `expectActions` expects none of
/// them; one with no `expectValues` leaves the values unchecked.
pub(super) fn check(
    tracked: &[Tracked],
    effects: &Effects,
    step: &Map<String, Value>,
    at: &str,
) -> Result<(), String> {
    let any_order = flag(step, "outboundInAnyOrder", false, at)?;
    outbound(effects, list(step, "expectOutbound", at)?, any_order, at)?;
    errors(effects, list(step, "expectErrors", at)?, at)?;
    actions(effects, list(step, "expectActions", at)?, at)?;
    match step.get("expectValues") {
        None => Ok(()),
        Some(Value::Array(want)) => values(tracked, want, at),
        Some(other) => Err(format!("{at}: `expectValues` must be a list, got {other}")),
    }
}

/// The list under `key`, empty when the step has none.
fn list<'a>(step: &'a Map<String, Value>, key: &str, at: &str) -> Result<&'a [Value], String> {
    match step.get(key) {
        None => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        Some(other) => Err(format!("{at}: `{key}` must be a list, got {other}")),
    }
}

fn outbound(effects: &Effects, want: &[Value], any_order: bool, at: &str) -> Result<(), String> {
    let have = &effects.outbound;
    let same = if any_order {
        let mut left: Vec<&Value> = have.iter().collect();
        have.len() == want.len()
            && want.iter().all(|call| {
                left.iter()
                    .position(|sent| json_eq(sent, call))
                    .map(|index| left.remove(index))
                    .is_some()
            })
    } else {
        have.len() == want.len()
            && have
                .iter()
                .zip(want)
                .all(|(sent, call)| json_eq(sent, call))
    };
    if same {
        Ok(())
    } else {
        Err(format!("{at}: sent {have:?}, expected {want:?}"))
    }
}

fn errors(effects: &Effects, want: &[Value], at: &str) -> Result<(), String> {
    if effects.errors.len() != want.len() {
        let have: Vec<String> = effects.errors.iter().map(ToString::to_string).collect();
        return Err(format!(
            "{at}: reported {have:?}, expected {} errors",
            want.len()
        ));
    }
    for (error, expected) in effects.errors.iter().zip(want) {
        let fields = mapping(expected, "expectErrors entry", at)?;
        crate::keys::assert_known_keys(fields, &["code", "message"], at)?;
        expect_error(error, expected, at)?;
    }
    Ok(())
}

fn actions(effects: &Effects, want: &[Value], at: &str) -> Result<(), String> {
    if effects.actions.len() != want.len() {
        return Err(format!(
            "{at}: dispatched {:?}, expected {want:?}",
            effects.actions
        ));
    }
    for (action, expected) in effects.actions.iter().zip(want) {
        let fields = mapping(expected, "expectActions entry", at)?;
        crate::keys::assert_known_keys(fields, &["name", "context", "userMessage"], at)?;
        for key in ["name", "context", "userMessage"] {
            let have = action.get(key);
            let wanted = fields.get(key);
            let same = match (have, wanted) {
                (Some(have), Some(wanted)) => json_eq(have, wanted),
                (None, None) => true,
                (Some(have), None) => {
                    key == "context" && have.as_object().is_some_and(Map::is_empty)
                }
                (None, Some(_)) => false,
            };
            if !same {
                return Err(format!(
                    "{at}: action {key} is {have:?}, expected {wanted:?}"
                ));
            }
        }
    }
    Ok(())
}

fn values(tracked: &[Tracked], want: &[Value], at: &str) -> Result<(), String> {
    let have: Vec<Value> = tracked.iter().map(Tracked::current).collect();
    if have.len() == want.len()
        && have
            .iter()
            .zip(want)
            .all(|(have, want)| json_eq(have, want))
    {
        Ok(())
    } else {
        Err(format!("{at}: values are {have:?}, expected {want:?}"))
    }
}

#[cfg(test)]
#[path = "expect_tests.rs"]
mod tests;
