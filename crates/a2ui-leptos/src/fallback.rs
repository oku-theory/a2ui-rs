//! What a node shows when no renderer draws it: pending, of an unknown type, or failed.
//!
//! Each fallback is a `hidden` span: it takes no layout and no focus, and it carries the node's
//! `data-node`, `data-component` and `data-state` as a rendered node does.

use leptos::prelude::{AnyView, ClassAttribute, CustomAttribute, GlobalAttributes, IntoAny};

use crate::view::NodeView;

/// The placeholder of a child named before it arrives: `span.a2ui-pending`.
pub(crate) fn pending(view: &NodeView) -> AnyView {
    hidden("a2ui-pending", "pending", Some(view))
}

/// The fallback of a component whose type the catalog does not define.
pub(crate) fn unknown_type(view: &NodeView) -> AnyView {
    hidden("a2ui-fallback", "unknown-type", Some(view))
}

/// The fallback of a node no renderer could draw; `None` when the node is gone.
pub(crate) fn render_error(view: Option<&NodeView>) -> AnyView {
    hidden("a2ui-fallback", "render-error", view)
}

fn hidden(class: &'static str, state: &'static str, view: Option<&NodeView>) -> AnyView {
    let node = view.map(|view| view.component_id.clone());
    let kind = view.and_then(|view| view.kind.clone());
    leptos::html::span()
        .class(class)
        .attr("data-node", node)
        .attr("data-component", kind)
        .attr("data-state", state)
        .hidden(true)
        .into_any()
}
