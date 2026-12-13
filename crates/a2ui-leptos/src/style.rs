//! The structural CSS: layout, visually-hidden text, focus outlines, forced colours and reduced
//! motion. It sets no colour, font or spacing: the host's CSS owns the look.

/// The structural CSS text, for a host that links it as a file under a strict CSP.
pub const STRUCTURAL_CSS: &str = include_str!("../structural.css");

/// The attribute that marks the `<style>` element [`inject_structural_css`] adds.
#[cfg(target_arch = "wasm32")]
const MARKER: &str = "data-a2ui-structural";

/// Adds [`STRUCTURAL_CSS`] to the page's `<head>` as a `<style>` element, once.
///
/// `nonce` is the page's CSP style nonce, set on the element when given. A later call finds the
/// element and adds nothing, whatever its nonce.
///
/// # Errors
///
/// [`ErrorKind::Style`](crate::ErrorKind::Style) when the page has no `<head>` or the browser
/// refuses to add the element.
#[cfg(target_arch = "wasm32")]
pub fn inject_structural_css(nonce: Option<&str>) -> Result<(), crate::Error> {
    use snafu::OptionExt;

    use crate::error::StyleSnafu;

    let document = leptos::prelude::document();
    let selector = format!("style[{MARKER}]");
    if document.query_selector(&selector).ok().flatten().is_some() {
        return Ok(());
    }
    let head = document.head().context(StyleSnafu)?;
    let style = document.create_element("style").ok().context(StyleSnafu)?;
    style.set_attribute(MARKER, "").ok().context(StyleSnafu)?;
    if let Some(nonce) = nonce {
        style
            .set_attribute("nonce", nonce)
            .ok()
            .context(StyleSnafu)?;
    }
    style.set_text_content(Some(STRUCTURAL_CSS));
    head.append_child(&style).ok().context(StyleSnafu)?;
    Ok(())
}

#[cfg(all(test, target_arch = "wasm32"))]
#[path = "style_browser_tests.rs"]
mod browser_tests;
