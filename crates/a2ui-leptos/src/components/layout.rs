//! Row, Column, Card and Divider: flex containers, a section and a rule.

use leptos::prelude::{AnyView, ClassAttribute, CustomAttribute, ElementChild, IntoAny};

use super::token;
use crate::error::Error;
use crate::frame::NodeCtx;

/// The `justify` values the catalog defines for Row and Column.
pub(crate) const JUSTIFY: [&str; 7] = [
    "start",
    "center",
    "end",
    "spaceBetween",
    "spaceAround",
    "spaceEvenly",
    "stretch",
];

/// The `align` values the catalog defines for Row and Column.
pub(crate) const ALIGN: [&str; 4] = ["start", "center", "end", "stretch"];

/// The `axis` values the catalog defines for Divider.
pub(crate) const AXIS: [&str; 2] = ["horizontal", "vertical"];

/// Renders a Row: `div.a2ui-row`, its children in a row.
pub(crate) fn row(ctx: &NodeCtx) -> Result<AnyView, Error> {
    Ok(flex(*ctx, "a2ui-row"))
}

/// Renders a Column: `div.a2ui-column`, its children in a column.
pub(crate) fn column(ctx: &NodeCtx) -> Result<AnyView, Error> {
    Ok(flex(*ctx, "a2ui-column"))
}

/// A flex container of class `class` with its `justify` and `align` as `data-*` tokens.
fn flex(ctx: NodeCtx, class: &'static str) -> AnyView {
    leptos::html::div()
        .class(class)
        .attr("role", move || ctx.labelled().then_some("group"))
        .attr("data-justify", move || {
            token(ctx.prop("justify"), &JUSTIFY, "start")
        })
        .attr("data-align", move || {
            token(ctx.prop("align"), &ALIGN, "stretch")
        })
        .child(ctx.children("children"))
        .into_any()
}

/// Renders a Card: `section.a2ui-card` around its one child.
pub(crate) fn card(ctx: &NodeCtx) -> Result<AnyView, Error> {
    Ok(leptos::html::section()
        .class("a2ui-card")
        .child(ctx.children("child"))
        .into_any())
}

/// Renders a Divider: `hr.a2ui-divider`, its `axis` as `data-axis` and `aria-orientation`.
pub(crate) fn divider(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let axis = move || token(ctx.prop("axis"), &AXIS, "horizontal");
    Ok(leptos::html::hr()
        .class("a2ui-divider")
        .attr("data-axis", axis)
        .attr("aria-orientation", axis)
        .into_any())
}
