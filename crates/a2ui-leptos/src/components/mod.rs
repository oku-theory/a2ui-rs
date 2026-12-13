//! The basic catalog's renderers, and the closed-set readers of their props.
//!
//! Every element name, class and `data-*` value here comes from a closed `match`: an agent's
//! string reaches the DOM only as a text node or as the value of a fixed attribute.

pub(crate) mod button;
pub(crate) mod choice;
pub(crate) mod field;
pub(crate) mod layout;
pub(crate) mod list;
pub(crate) mod media;
pub(crate) mod modal;
pub(crate) mod tabs;
pub(crate) mod text;

use a2ui_runtime::Prop;
use serde_json::Value;

/// The value a plain or bound prop holds; `None` for nodes, lists, objects and actions.
pub(crate) fn value(prop: Option<Prop>) -> Option<Value> {
    match prop? {
        Prop::Plain(value) | Prop::Binding { value, .. } => Some(value),
        _ => None,
    }
}

/// The string a prop holds; anything else, an unset binding included, is empty.
pub(crate) fn string(prop: Option<Prop>) -> String {
    match value(prop) {
        Some(Value::String(text)) => text,
        _ => String::new(),
    }
}

/// The token `prop` holds when it is one of `allowed`, else `default`: never the agent's string.
pub(crate) fn token(
    prop: Option<Prop>,
    allowed: &[&'static str],
    default: &'static str,
) -> &'static str {
    let held = value(prop);
    let held = held.as_ref().and_then(Value::as_str);
    allowed
        .iter()
        .find(|token| Some(**token) == held)
        .copied()
        .unwrap_or(default)
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
