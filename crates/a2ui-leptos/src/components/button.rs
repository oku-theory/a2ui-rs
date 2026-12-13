//! Button: a native `button` whose click fires the node's `action` as a user gesture.
//!
//! The child renders inside a `span`; with no `accessibility.label` (which the frame sets as
//! `aria-label`) the button names itself by that span through `aria-labelledby`, so an explicit
//! label wins and the button carries one name. A native button turns Enter and Space into a
//! click, so every activation takes the same path.
//!
//! A failed error check blocks the button with `aria-disabled` and a click that fires nothing,
//! never the `disabled` attribute: a natively disabled button leaves the tab order and is not
//! announced, so the user could not reach the message that says why.

use leptos::ev;
use leptos::prelude::{
    AnyView, ClassAttribute, CustomAttribute, ElementChild, GlobalAttributes, IntoAny, OnAttribute,
    untrack,
};

use super::token;
use crate::error::Error;
use crate::frame::NodeCtx;

/// The Button variants; the first is the catalog's default.
const VARIANTS: [&str; 3] = ["default", "primary", "borderless"];

/// Renders a Button: `button.a2ui-button` holding its child, its `variant` as `data-variant`.
pub(crate) fn render(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let content = ctx.dom_id("content");
    let labelled_by = content.clone();
    Ok(leptos::html::button()
        .attr("type", "button")
        .class("a2ui-button")
        .attr("data-variant", move || {
            token(ctx.prop("variant"), &VARIANTS, VARIANTS[0])
        })
        .attr("aria-labelledby", move || {
            (!ctx.labelled()).then(|| labelled_by.clone())
        })
        .attr("aria-invalid", move || ctx.aria_invalid())
        .attr("aria-disabled", move || ctx.aria_invalid())
        .on(ev::click, move |_| {
            if !untrack(|| ctx.invalid()) {
                ctx.invoke("action", true);
            }
        })
        .child(
            leptos::html::span()
                .id(content)
                .class("a2ui-button-content")
                .child(ctx.children("child")),
        )
        .into_any())
}
