//! Text: a `div.a2ui-text` holding one `p` per paragraph of its inline Markdown.

use leptos::prelude::{AnyView, ClassAttribute, CustomAttribute, ElementChild, IntoAny};

use super::{string, token};
use crate::error::Error;
use crate::frame::NodeCtx;
use crate::markdown::{self, Inline};

/// The Text variants the catalog defines; anything else renders as `body`.
pub(crate) const VARIANTS: [&str; 2] = ["caption", "body"];

/// Renders a Text node: its `variant` as `data-variant`, its `text` as paragraphs.
///
/// A `p` cannot hold a `p`, so the element is a `div` and each paragraph is its own `p`.
pub(crate) fn render(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    Ok(leptos::html::div()
        .class("a2ui-text")
        .attr("role", move || ctx.labelled().then_some("group"))
        .attr("data-variant", move || {
            token(ctx.prop("variant"), &VARIANTS, "body")
        })
        .child(move || paragraphs(&string(ctx.prop("text"))))
        .into_any())
}

/// The `p` elements of `text`, from the closed set the Markdown subset yields.
fn paragraphs(text: &str) -> Vec<AnyView> {
    markdown::parse(text)
        .into_iter()
        .map(|runs| leptos::html::p().child(inlines(runs)).into_any())
        .collect()
}

fn inlines(runs: Vec<Inline>) -> Vec<AnyView> {
    runs.into_iter().map(inline).collect()
}

fn inline(run: Inline) -> AnyView {
    match run {
        Inline::Text(text) => text.into_any(),
        Inline::Strong(runs) => leptos::html::strong().child(inlines(runs)).into_any(),
        Inline::Em(runs) => leptos::html::em().child(inlines(runs)).into_any(),
        Inline::Code(text) => leptos::html::code().child(text).into_any(),
    }
}
