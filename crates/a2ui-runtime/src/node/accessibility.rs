//! The accessibility attributes of a node, as its component sent them.

use serde_json::Value;

/// How a screen reader announces updates to a node (`aria-live`).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Live {
    /// No announcement; the default.
    #[default]
    Off,
    /// Announced when the user pauses.
    Polite,
    /// Announced at once, interrupting the user.
    Assertive,
}

/// The `accessibility` attributes of a component, as literals.
///
/// A `label`, `description` or `hidden` that is a path or a call holds no value yet: Plan 6 T1
/// resolves them reactively. The schema has already refused anything else, so the other values
/// cannot come from a message. A catalog that declares `accessibility` with another shape still
/// reaches this reader; a value of the wrong type reads as absent, never as an error.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accessibility {
    /// A short name for assistive technologies, when a literal.
    pub label: Option<String>,
    /// Additional help for assistive technologies, when a literal.
    pub description: Option<String>,
    /// How updates are announced.
    pub live: Live,
    /// Whether assistive technologies skip the node and its children, when a literal.
    pub hidden: Option<bool>,
}

impl Accessibility {
    /// The attributes of the component's `accessibility` value, `None` when it has none.
    pub(crate) fn of(value: Option<&Value>) -> Option<Self> {
        let map = value?.as_object()?;
        let text = |key: &str| map.get(key).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            label: text("label"),
            description: text("description"),
            live: match map.get("live").and_then(Value::as_str) {
                Some("polite") => Live::Polite,
                Some("assertive") => Live::Assertive,
                _ => Live::Off,
            },
            hidden: map.get("hidden").and_then(Value::as_bool),
        })
    }
}
