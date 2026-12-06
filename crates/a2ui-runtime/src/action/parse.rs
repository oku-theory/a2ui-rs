//! Reads an action from its JSON shape.

use serde_json::{Map, Value};

use super::Action;
use crate::error::{Error, ProcessFailure};

/// An `INVALID_ACTION` error saying `reason`.
fn invalid(reason: &str) -> Error {
    ProcessFailure::InvalidAction {
        reason: reason.into(),
    }
    .into()
}

impl Action {
    /// The action `value` holds: `{"event": {...}}` or `{"functionCall": {...}}`.
    ///
    /// An event needs a string `name`; its `userMessage` is absent, `null`, a string or a
    /// binding, and its `context` an object. A message that is a literal other than a string
    /// is refused here; one a binding resolves to is checked when the event is reported.
    ///
    /// # Errors
    ///
    /// An `INVALID_ACTION` error for a value that is not one of the two forms, one with another
    /// key, an event with no name or a malformed `userMessage` or `context`, or a function call
    /// that is not an object.
    pub fn parse(value: &Value) -> Result<Self, Error> {
        let Some(map) = value.as_object() else {
            return Err(invalid("an action is an object"));
        };
        match (map.len(), map.get("event"), map.get("functionCall")) {
            (1, Some(event), None) => event_of(event),
            (1, None, Some(Value::Object(call))) => Ok(Self::Function(call.clone())),
            (1, None, Some(_)) => Err(invalid("a function call is an object")),
            _ => Err(invalid("an action holds one of 'event' and 'functionCall'")),
        }
    }
}

/// The event `value` describes.
fn event_of(value: &Value) -> Result<Action, Error> {
    let Some(event) = value.as_object() else {
        return Err(invalid("an event is an object"));
    };
    if event
        .keys()
        .any(|key| !matches!(key.as_str(), "name" | "userMessage" | "context"))
    {
        return Err(invalid(
            "an event holds only 'name', 'userMessage' and 'context'",
        ));
    }
    let Some(Value::String(name)) = event.get("name") else {
        return Err(invalid("an event needs a string name"));
    };
    Ok(Action::Event {
        name: name.clone(),
        user_message: user_message_of(event)?,
        context: context_of(event)?,
    })
}

/// The `userMessage` expression of `event`, none for an absent or `null` one.
fn user_message_of(event: &Map<String, Value>) -> Result<Option<Value>, Error> {
    match event.get("userMessage") {
        None | Some(Value::Null) => Ok(None),
        Some(message @ (Value::String(_) | Value::Object(_))) => Ok(Some(message.clone())),
        Some(_) => Err(invalid("a user message is a string or a binding")),
    }
}

/// The `context` entries of `event`, in document order.
fn context_of(event: &Map<String, Value>) -> Result<Vec<(String, Value)>, Error> {
    match event.get("context") {
        None => Ok(Vec::new()),
        Some(Value::Object(context)) => Ok(context
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()),
        Some(_) => Err(invalid("a context is an object")),
    }
}
