//! The accessibility attributes of a node, as its component sent them.

use serde_json::{Map, Value};

use super::Node;
use super::delta::Reads;
use super::resolve::Builder;
use crate::coerce;
use crate::error::Error;
use crate::processor::{Resolved, ScopeSpec};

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

/// The `accessibility` attributes of a component, as read in the node's scope.
///
/// A `label`, `description` or `hidden` that is a path or a call holds what it reads now, and
/// follows its dependencies: a write to a path it reads, or the answer of a call it waits for,
/// refreshes the node and sets `accessibility` in its `Updated` change. While a call waits or
/// after it failed, the field is `None`. For `hidden`, `None` reads as not hidden: a binding that
/// is pending or failed fails open, because wrongly hiding content from assistive technology is
/// worse than exposing it. A key the
/// component omits, and a path that reads `null` (unset), are `None` too, never an empty label.
/// A value of another type is coerced like a prop's (`5` reads as `"5"`), never an error.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accessibility {
    /// A short name for assistive technologies.
    pub label: Option<String>,
    /// Additional help for assistive technologies.
    pub description: Option<String>,
    /// How updates are announced.
    pub live: Live,
    /// Whether assistive technologies skip the node and its children. `None` (no key, an unset
    /// path, a pending or failed call) is not hidden: it fails open, deliberately.
    pub hidden: Option<bool>,
}

impl<E> Builder<'_, E>
where
    E: FnMut(&Value, ScopeSpec) -> Resolved,
{
    /// The attributes of `value`, a component's `accessibility` key, read in `node`'s scope.
    ///
    /// `None` when the component has none. What a binding read or asked for goes to `reads`.
    pub(super) fn accessibility(
        &mut self,
        node: &Node,
        value: Option<&Value>,
        reads: &mut Reads,
    ) -> Result<Option<Accessibility>, Error> {
        let Some(map) = value.and_then(Value::as_object) else {
            return Ok(None);
        };
        let label = self
            .read_field(node, map, "label", reads)?
            .map(|v| coerce::text(&v));
        let description = self
            .read_field(node, map, "description", reads)?
            .map(|v| coerce::text(&v));
        let hidden = self
            .read_field(node, map, "hidden", reads)?
            .map(|v| coerce::boolean(&v));
        let live = match map.get("live").and_then(Value::as_str) {
            Some("polite") => Live::Polite,
            Some("assertive") => Live::Assertive,
            // A validated component has `off` or no `live`; anything else was never admitted.
            _ => Live::Off,
        };
        Ok(Some(Accessibility {
            label,
            description,
            live,
            hidden,
        }))
    }

    /// What the binding at `key` of `map` reads now, or `None` without a value: the key is
    /// omitted, it reads `null` (an unset path), or a call waits or failed.
    fn read_field(
        &mut self,
        node: &Node,
        map: &Map<String, Value>,
        key: &str,
        reads: &mut Reads,
    ) -> Result<Option<Value>, Error> {
        let Some(binding) = map.get(key) else {
            return Ok(None);
        };
        let resolved = self.evaluate(node, binding, reads)?;
        let unset = resolved.pending || resolved.failed || resolved.value.is_null();
        Ok((!unset).then_some(resolved.value))
    }
}
