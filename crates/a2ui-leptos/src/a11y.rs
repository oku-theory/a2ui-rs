//! A node's `accessibility` attributes as ARIA: the pure mapping the frame applies to every node.
//!
//! `label` is `aria-label`; `description` is a visually hidden element the node's
//! `aria-describedby` names; `live` is `aria-live`; `hidden` is the `hidden` attribute with
//! `aria-hidden="true"` and `inert`, so nothing under it takes focus.

use a2ui_runtime::{Accessibility, Live};

/// The `aria-label` of a node: its `accessibility.label`.
pub(crate) fn label(accessibility: Option<&Accessibility>) -> Option<String> {
    accessibility?.label.clone()
}

/// The `aria-live` of a node: `polite` or `assertive`; `off`, the default, sets nothing.
pub(crate) fn live(accessibility: Option<&Accessibility>) -> Option<&'static str> {
    match accessibility?.live {
        Live::Polite => Some("polite"),
        Live::Assertive => Some("assertive"),
        // `Off`, and a politeness a later runtime adds: announcing nothing is the safe reading.
        _ => None,
    }
}

/// Whether the node and its subtree are hidden: only an explicit `hidden: true`.
pub(crate) fn hidden(accessibility: Option<&Accessibility>) -> bool {
    accessibility.and_then(|accessibility| accessibility.hidden) == Some(true)
}

/// The text of the node's description element: its `accessibility.description`, unless the node
/// is hidden, which takes its description out of the accessibility tree with it.
pub(crate) fn description(accessibility: Option<&Accessibility>) -> Option<String> {
    if hidden(accessibility) {
        return None;
    }
    accessibility?
        .description
        .clone()
        .filter(|text| !text.is_empty())
}

#[cfg(test)]
#[path = "a11y_tests.rs"]
mod tests;
