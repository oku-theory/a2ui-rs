//! List: a `ul` of `li`, one per child, its children fixed or repeated from a template.

use a2ui_runtime::NodeId;
use leptos::prelude::{AnyView, ClassAttribute, CustomAttribute, ElementChild, For, IntoAny};
use leptos::view;

use super::layout::ALIGN;
use super::token;
use crate::error::Error;
use crate::frame::NodeCtx;

/// The `direction` values the catalog defines for List.
pub(crate) const DIRECTIONS: [&str; 2] = ["vertical", "horizontal"];

/// Renders a List: `ul.a2ui-list` with `role="list"`, each child in a `li` with `role="listitem"`.
///
/// The roles are explicit because a `ul` styled with `list-style: none` loses its list role in
/// WebKit. The items are keyed by node, and the runtime keys a template item by its position, so
/// each position keeps its `li` as the data grows, shrinks or reorders: the data moves, not the
/// element.
pub(crate) fn render(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let items = view! {
        <For
            each=move || ctx.child_ids("children")
            key=|node: &NodeId| *node
            children=move |node| {
                leptos::html::li().attr("role", "listitem").child(ctx.child(node))
            }
        />
    };
    Ok(leptos::html::ul()
        .class("a2ui-list")
        .attr("role", "list")
        .attr("data-direction", move || {
            token(ctx.prop("direction"), &DIRECTIONS, "vertical")
        })
        .attr("data-align", move || {
            token(ctx.prop("align"), &ALIGN, "stretch")
        })
        .child(items)
        .into_any())
}
