//! A case's controls: typing into one as a user does, and reading back the value one shows.

use std::collections::BTreeMap;

use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, Event, EventInit, HtmlInputElement, HtmlTextAreaElement};
use serde_json::Value;

/// Types `value` into the control of node `target`, as the browser reports it: the value set,
/// then a bubbling `input` event.
pub fn user_input(
    nodes: &BTreeMap<String, Element>,
    target: &str,
    value: &Value,
    at: &str,
) -> Result<(), String> {
    let control = nodes
        .get(target)
        .and_then(|node| node.query_selector("input, textarea").ok().flatten())
        .ok_or_else(|| format!("{at}: `{target}` renders no control"))?;
    let text = match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    if let Some(input) = control.dyn_ref::<HtmlInputElement>() {
        input.set_value(&text);
    } else if let Some(area) = control.dyn_ref::<HtmlTextAreaElement>() {
        area.set_value(&text);
    }
    let init = EventInit::new();
    init.set_bubbles(true);
    let event = Event::new_with_event_init_dict("input", &init)
        .map_err(|error| format!("{at}: input event: {error:?}"))?;
    control
        .dispatch_event(&event)
        .map_err(|error| format!("{at}: dispatch: {error:?}"))?;
    Ok(())
}

/// The value the control inside `element` shows: a number for a range, else its text.
pub fn control_value(element: &Element) -> Value {
    let Ok(Some(control)) = element.query_selector("input, textarea") else {
        return Value::Null;
    };
    if let Some(area) = control.dyn_ref::<HtmlTextAreaElement>() {
        return area.value().into();
    }
    let Some(input) = control.dyn_ref::<HtmlInputElement>() else {
        return Value::Null;
    };
    let text = input.value();
    if input.type_() == "range" {
        return serde_json::from_str::<serde_json::Number>(&text)
            .map_or(Value::Null, Value::Number);
    }
    text.into()
}
