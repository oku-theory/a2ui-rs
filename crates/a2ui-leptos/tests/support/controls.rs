//! A case's controls: typing into one or clicking its choices as a user does, reading back the
//! value one shows, and the element that answers for a node in the accessibility tree.

use std::collections::BTreeMap;

use super::aria;

use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{
    Element, Event, EventInit, HtmlElement, HtmlInputElement, HtmlTextAreaElement,
};
use serde_json::Value;

/// Gives node `target` the input `value` as a user does: on checkboxes and radios, a click on
/// each whose state differs from `value` (a bool, or the list of values to check); on any other
/// control, the value typed, then a bubbling `input` event.
pub fn user_input(
    nodes: &BTreeMap<String, Element>,
    target: &str,
    value: &Value,
    at: &str,
) -> Result<(), String> {
    let node = nodes
        .get(target)
        .ok_or_else(|| format!("{at}: `{target}` is not rendered"))?;
    if node.get_attribute("data-component").as_deref() == Some("Tabs") {
        let index = value
            .as_u64()
            .and_then(|index| u32::try_from(index).ok())
            .ok_or_else(|| format!("{at}: `{target}` takes a tab index, not {value}"))?;
        let tab = node
            .query_selector_all(":scope > [role=tablist] > [role=tab]")
            .ok()
            .and_then(|tabs| tabs.item(index))
            .and_then(|tab| tab.dyn_into::<HtmlElement>().ok())
            .ok_or_else(|| format!("{at}: `{target}` has no tab {index}"))?;
        tab.click();
        return Ok(());
    }
    let choices = choices(node);
    if !choices.is_empty() {
        for choice in &choices {
            let wanted = match value {
                Value::Bool(wanted) => *wanted,
                Value::Array(items) => items
                    .iter()
                    .any(|item| item.as_str() == Some(&choice.value())),
                other => return Err(format!("{at}: `{target}` takes no input {other}")),
            };
            if choice.checked() != wanted {
                choice.click();
            }
        }
        return Ok(());
    }
    let control = node
        .query_selector("input, textarea")
        .ok()
        .flatten()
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

/// A `datetime-local` value in the seconds form RFC 3339 uses: the browser's normalized string
/// drops zero seconds (`T08:00` for `T08:00:00`), the same instant.
fn with_seconds(text: String) -> String {
    match text.split_once('T') {
        Some((_, time)) if time.len() == 5 => format!("{text}:00"),
        _ => text,
    }
}

/// The checkboxes and radios inside `element`, in document order.
fn choices(element: &Element) -> Vec<HtmlInputElement> {
    let Ok(found) = element.query_selector_all("input[type=checkbox], input[type=radio]") else {
        return Vec::new();
    };
    (0..found.length())
        .filter_map(|index| found.item(index))
        .filter_map(|node| node.dyn_into::<HtmlInputElement>().ok())
        .collect()
}

/// The value the control inside `element` shows: a ChoicePicker's checked values, a CheckBox's
/// state, a range's number, else the control's text.
pub fn control_value(element: &Element) -> Value {
    match element.get_attribute("data-component").as_deref() {
        Some("ChoicePicker") => {
            return choices(element)
                .iter()
                .filter(|choice| choice.checked())
                .map(|choice| Value::String(choice.value()))
                .collect();
        }
        Some("CheckBox") => {
            return choices(element)
                .first()
                .map_or(Value::Null, |choice| choice.checked().into());
        }
        _ => {}
    }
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
    match input.type_().as_str() {
        "range" => {
            serde_json::from_str::<serde_json::Number>(&text).map_or(Value::Null, Value::Number)
        }
        "datetime-local" => with_seconds(text).into(),
        _ => text.into(),
    }
}

/// The element that answers for node `element` in the accessibility tree: its one form control
/// when it holds exactly one, else the node's own element. A ChoicePicker answers as its group,
/// whatever its number of options.
fn accessible(element: &Element) -> Element {
    if element.get_attribute("data-component").as_deref() == Some("ChoicePicker") {
        return element.clone();
    }
    let Ok(found) = element.query_selector_all("input, textarea, select") else {
        return element.clone();
    };
    match (found.length(), found.item(0)) {
        (1, Some(control)) => control.dyn_into().unwrap_or_else(|_| element.clone()),
        _ => element.clone(),
    }
}

/// The ARIA role of node `element`, read on the element that answers for it.
pub fn role(element: &Element) -> Option<String> {
    let target = accessible(element);
    let list = target.attributes();
    let attributes = (0..list.length())
        .filter_map(|index| list.item(index))
        .map(|attribute| (attribute.name(), attribute.value()))
        .collect();
    aria::role(&target.local_name(), &attributes)
}

/// Whether node `element` is checked, read on the element that answers for it: an input's
/// state, else its `aria-checked`.
pub fn checked(element: &Element) -> Option<bool> {
    let target = accessible(element);
    if let Some(input) = target.dyn_ref::<HtmlInputElement>() {
        return Some(input.checked());
    }
    target
        .get_attribute("aria-checked")
        .map(|state| state == "true")
}
