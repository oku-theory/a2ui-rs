//! What a step produced, judged against what it expects: errors, actions, and the references a
//! later message makes to an earlier outbound one.

#[cfg(target_arch = "wasm32")]
use a2ui_conformance::expect_error;
use a2ui_conformance::json_eq;
#[cfg(target_arch = "wasm32")]
use a2ui_leptos::Error;
use serde_json::{Map, Value};

/// An error the host reported, and its verdict against the step's entry at its place.
#[derive(Debug)]
pub struct Reported {
    /// The error's debug form, to read a failure by.
    pub text: String,
    /// `None` when the step expects no entry at this place.
    pub verdict: Option<Result<(), String>>,
}

/// The errors the host reported, each judged as it arrives against the running step's entries.
///
/// The host hands an error by reference only, and a runtime error is not `Clone`: it is judged
/// while it is in hand.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, Default)]
pub struct Reports {
    expected: Vec<Value>,
    at: String,
    start: usize,
    seen: Vec<Reported>,
}

#[cfg(target_arch = "wasm32")]
impl Reports {
    /// Starts step `at`, whose errors are to match `expected` in order.
    pub fn begin(&mut self, expected: &[Value], at: &str) {
        self.expected = expected.to_vec();
        self.at = at.to_owned();
        self.start = self.seen.len();
    }

    /// Records `error`, judged against the running step's entry at its place.
    pub fn record(&mut self, error: &Error) {
        let place = self.seen.len() - self.start;
        let verdict = self.expected.get(place).map(|want| match error.runtime() {
            Some(runtime) => expect_error(runtime, want, &self.at),
            None => Err(format!("{}: {error} is not a runtime error", self.at)),
        });
        self.seen.push(Reported {
            text: format!("{error:?}"),
            verdict,
        });
    }

    /// The errors the running step reported.
    pub fn step(&self) -> &[Reported] {
        &self.seen[self.start..]
    }

    /// Every error reported so far, emptied.
    pub fn drain(&mut self) -> Vec<Reported> {
        self.start = 0;
        std::mem::take(&mut self.seen)
    }
}

/// Every way the errors `reported` disagree with `expected`, in order.
pub fn errors(reported: &[Reported], expected: &[Value], at: &str) -> Vec<String> {
    if reported.len() != expected.len() {
        let have: Vec<&str> = reported.iter().map(|error| error.text.as_str()).collect();
        return vec![format!(
            "{at}: reported {have:?}, expected {} errors",
            expected.len()
        )];
    }
    reported
        .iter()
        .filter_map(|error| match &error.verdict {
            Some(Err(failure)) => Some(failure.clone()),
            Some(Ok(())) => None,
            None => Some(format!("{at}: {} was not judged", error.text)),
        })
        .collect()
}

/// Whether outbound message `have` deep-equals `want`, where `{"$match": "any"}` in `want`
/// matches any value but `null`, as the conformance guide states for generated fields.
pub fn outbound_eq(have: &Value, want: &Value) -> bool {
    match (have, want) {
        (Value::Null, _) => want == &Value::Null,
        (_, Value::Object(fields))
            if fields.len() == 1 && fields.get("$match") == Some(&Value::from("any")) =>
        {
            true
        }
        (Value::Array(xs), Value::Array(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| outbound_eq(x, y))
        }
        (Value::Object(xs), Value::Object(ys)) => {
            xs.len() == ys.len()
                && ys
                    .iter()
                    .all(|(key, y)| xs.get(key).is_some_and(|x| outbound_eq(x, y)))
        }
        _ => json_eq(have, want),
    }
}

/// The `action` payloads among the outbound messages `sent`, in order.
pub fn actions(sent: &[Value]) -> Vec<&Value> {
    sent.iter()
        .filter_map(|message| message.get("action"))
        .collect()
}

/// Every way the actions `have` disagree with `expected`.
///
/// Each field an entry names is compared; `name`, `context` and `userMessage` must also be absent
/// when the entry omits them, an empty `context` standing for none.
pub fn compare_actions(have: &[&Value], expected: &[Value], at: &str) -> Vec<String> {
    if have.len() != expected.len() {
        return vec![format!("{at}: dispatched {have:?}, expected {expected:?}")];
    }
    let mut found = Vec::new();
    for (action, want) in have.iter().zip(expected) {
        let Value::Object(fields) = want else {
            found.push(format!("{at}: action entry {want} is not a mapping"));
            continue;
        };
        for (key, wanted) in fields {
            if !action.get(key).is_some_and(|have| json_eq(have, wanted)) {
                found.push(format!(
                    "{at}: action {key} is {:?}, expected {wanted}",
                    action.get(key)
                ));
            }
        }
        for key in ["name", "context", "userMessage"] {
            let extra = match (action.get(key), fields.contains_key(key)) {
                (Some(Value::Object(context)), false) if key == "context" => !context.is_empty(),
                (Some(_), false) => true,
                _ => false,
            };
            if extra {
                found.push(format!("{at}: action has an unexpected {key}"));
            }
        }
    }
    found
}

/// `message` with each `{"$ref": "lastCallId"}` replaced by the id of the last
/// `callAgentFunction` in `sent`.
///
/// # Errors
///
/// A `$ref` other than `lastCallId`, or one made before any call was sent.
pub fn resolve_refs(message: &Value, sent: &[Value], at: &str) -> Result<Value, String> {
    Ok(match message {
        Value::Object(fields) if fields.contains_key("$ref") => {
            if fields.len() != 1 || fields.get("$ref") != Some(&Value::from("lastCallId")) {
                return Err(format!("{at}: unknown reference {message}"));
            }
            sent.iter()
                .rev()
                .find_map(|sent| sent.get("callAgentFunction")?.get("functionCallId"))
                .cloned()
                .ok_or_else(|| format!("{at}: lastCallId before any agent call"))?
        }
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| Ok((key.clone(), resolve_refs(value, sent, at)?)))
                .collect::<Result<Map<_, _>, String>>()?,
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| resolve_refs(item, sent, at))
                .collect::<Result<_, _>>()?,
        ),
        other => other.clone(),
    })
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
#[path = "effects_tests.rs"]
mod effects_tests;
