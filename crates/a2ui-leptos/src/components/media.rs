//! Image, Video, AudioPlayer and Icon: media loaded only from admitted URLs, glyphs only from
//! the crate's table.
//!
//! Each node is a wrapper the frame names. A media URL passes the host's [`UrlPolicy`]
//! (crate::UrlPolicy): a refused one replaces the media element with the hidden
//! `span.a2ui-blocked` (`data-state="blocked-url"`), so no request is made. `autoplay` is never
//! set, `controls` always is, and an image loads lazily with no referrer. The catalog has no
//! caption or track prop, so a Video carries none: captions are the agent's to send as Text.

use a2ui_runtime::Prop;
use leptos::prelude::{
    AnyView, ClassAttribute, CustomAttribute, ElementChild, Get, GlobalAttributes, IntoAny, Memo,
};
use serde_json::Value;

use super::{string, token, value};
use crate::error::Error;
use crate::frame::NodeCtx;
use crate::icons;

/// The Image `fit` values, the CSS `object-fit` each names.
pub(crate) const FITS: [&str; 5] = ["contain", "cover", "fill", "none", "scaleDown"];

/// The Image `variant` values.
pub(crate) const IMAGE_VARIANTS: [&str; 6] = [
    "icon",
    "avatar",
    "smallFeature",
    "mediumFeature",
    "largeFeature",
    "header",
];

/// Renders an Image: an `img` named by its `description`, decorative (`alt=""`) without one.
pub(crate) fn image(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let blocked = blocked_memo(ctx, "url");
    Ok(leptos::html::span()
        .class("a2ui-image")
        .attr("role", move || ctx.labelled().then_some("group"))
        .attr("data-variant", move || {
            token(ctx.prop("variant"), &IMAGE_VARIANTS, "mediumFeature")
        })
        .child(move || {
            if blocked.get() {
                return blocked_marker();
            }
            // The referrer policy and lazy loading are set before the source they govern.
            leptos::html::img()
                .attr("referrerpolicy", "no-referrer")
                .attr("loading", "lazy")
                .attr("decoding", "async")
                .attr("data-fit", move || token(ctx.prop("fit"), &FITS, "fill"))
                .attr("alt", move || string(ctx.prop("description")))
                .attr("src", move || ctx.source("url").url())
                .into_any()
        })
        .into_any())
}

/// Renders a Video: a native `video` with its controls and, when admitted, its poster.
pub(crate) fn video(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let blocked = blocked_memo(ctx, "url");
    Ok(leptos::html::span()
        .class("a2ui-video")
        .attr("role", move || ctx.labelled().then_some("group"))
        .child(move || {
            if blocked.get() {
                return blocked_marker();
            }
            leptos::html::video()
                .attr("controls", "")
                .attr("preload", "metadata")
                .attr("poster", move || ctx.source("posterUrl").url())
                .attr("src", move || ctx.source("url").url())
                .into_any()
        })
        .into_any())
}

/// Renders an AudioPlayer: a `figure` of a native `audio`, captioned by its `description`.
pub(crate) fn audio_player(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let blocked = blocked_memo(ctx, "url");
    let caption = move || {
        let text = string(ctx.prop("description"));
        (!text.is_empty()).then(|| leptos::html::figcaption().child(text))
    };
    Ok(leptos::html::figure()
        .class("a2ui-audio")
        .child(move || {
            if blocked.get() {
                return blocked_marker();
            }
            leptos::html::audio()
                .attr("controls", "")
                .attr("preload", "metadata")
                .attr("src", move || ctx.source("url").url())
                .into_any()
        })
        .child(caption)
        .into_any())
}

/// Renders an Icon: an `svg` glyph, hidden from assistive technology; the node is an `img`
/// named by its `accessibility.label` when it has one.
///
/// A name outside the table, or a `{svgPath}` the path check refuses, renders the hidden
/// `span.a2ui-fallback` (`data-state="unknown-icon"`) instead.
pub(crate) fn icon(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    Ok(leptos::html::span()
        .class("a2ui-icon")
        .attr("role", move || ctx.labelled().then_some("img"))
        .child(move || match shape(ctx.prop("name")) {
            Some((name, path)) => leptos::svg::svg()
                .attr("viewBox", icons::VIEW_BOX)
                .attr("aria-hidden", "true")
                .attr("focusable", "false")
                .attr("data-icon", name)
                .child(leptos::svg::path().attr("d", path))
                .into_any(),
            None => leptos::html::span()
                .class("a2ui-fallback")
                .attr("data-state", "unknown-icon")
                .hidden(true)
                .into_any(),
        })
        .into_any())
}

/// The glyph an Icon `name` draws: the table's name and path for a catalog name, or no name and
/// the agent's path for a `{svgPath}` that passes the check.
pub(crate) fn shape(name: Option<Prop>) -> Option<(Option<&'static str>, String)> {
    if let Some(Prop::Object(fields)) = &name {
        let (_, svg_path) = fields.iter().find(|(field, _)| field == "svgPath")?;
        let path = match value(Some(svg_path.clone())) {
            Some(Value::String(path)) => path,
            _ => return None,
        };
        return icons::valid_path(&path).then_some((None, path));
    }
    match value(name) {
        Some(Value::String(name)) => {
            icons::glyph(&name).map(|(name, path)| (Some(name), path.to_owned()))
        }
        _ => None,
    }
}

/// Whether the media URL property `name` is refused, as a memo: the element is swapped only when
/// that changes, never when an admitted URL changes to another.
fn blocked_memo(ctx: NodeCtx, name: &'static str) -> Memo<bool> {
    Memo::new(move |_| ctx.source(name) == crate::url_policy::Source::Blocked)
}

/// The hidden marker a refused media URL leaves in place of its element.
fn blocked_marker() -> AnyView {
    leptos::html::span()
        .class("a2ui-blocked")
        .attr("data-state", "blocked-url")
        .hidden(true)
        .into_any()
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
