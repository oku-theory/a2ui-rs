//! What makes two calls the same call: catalog, name and canonical arguments.

use serde_json::Value;

use crate::evaluate::AgentRequest;

/// The identity of a call for sharing and caching, equal for arguments in any key order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CallKey {
    catalog_id: String,
    name: String,
    args: String,
}

impl CallKey {
    /// The key of `request`.
    pub(crate) fn of(request: &AgentRequest) -> Self {
        Self {
            catalog_id: request.catalog_id.clone(),
            name: request.name.clone(),
            args: canonical(&Value::Object(request.args.clone())),
        }
    }
}

/// One step of [`canonical`]: a value still to print, or text to emit as it is.
enum Step<'v> {
    Value(&'v Value),
    Text(&'static str),
    Key(&'v str),
}

/// `value` as JSON text with object keys sorted at every depth and `-0.0` printed as `0`.
///
/// Iterative, so the nesting of agent-chosen arguments cannot exhaust the stack.
pub(crate) fn canonical(value: &Value) -> String {
    let mut out = String::new();
    let mut stack = vec![Step::Value(value)];
    while let Some(step) = stack.pop() {
        match step {
            Step::Text(text) => out.push_str(text),
            Step::Key(key) => push_text(&mut out, key),
            Step::Value(Value::Array(items)) => {
                out.push('[');
                stack.push(Step::Text("]"));
                for (position, item) in items.iter().enumerate().rev() {
                    stack.push(Step::Value(item));
                    if position > 0 {
                        stack.push(Step::Text(","));
                    }
                }
            }
            Step::Value(Value::Object(members)) => {
                out.push('{');
                stack.push(Step::Text("}"));
                let mut sorted: Vec<_> = members.iter().collect();
                sorted.sort_by_key(|(key, _)| key.as_str());
                for (position, (key, member)) in sorted.into_iter().enumerate().rev() {
                    stack.push(Step::Value(member));
                    stack.push(Step::Text(":"));
                    stack.push(Step::Key(key));
                    if position > 0 {
                        stack.push(Step::Text(","));
                    }
                }
            }
            Step::Value(Value::String(text)) => push_text(&mut out, text),
            Step::Value(Value::Number(number)) if number.as_f64() == Some(0.0) => {
                out.push('0');
            }
            Step::Value(scalar) => out.push_str(&scalar.to_string()),
        }
    }
    out
}

/// Appends `text` to `out` as a JSON string.
fn push_text(out: &mut String, text: &str) {
    out.push_str(&Value::String(text.to_owned()).to_string());
}

#[cfg(test)]
#[path = "key_tests.rs"]
mod tests;
