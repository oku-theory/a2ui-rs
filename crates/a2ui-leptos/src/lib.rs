//! Leptos renderer for A2UI v1.0 surfaces.
//!
//! The crate renders the node tree an `a2ui-runtime` processor resolves, in the browser, with
//! Leptos in client-side rendering. Browser-only code is built for `wasm32` targets alone, so the
//! crate also builds, and its reactive parts are tested, natively. With the `ssr` feature, native
//! only, `Host::render_surface_to_html` renders a surface to an HTML string without a page.

// With `ssr`, Leptos builds no event handler or property, so a mounted view would panic at its
// first one: Cargo feature unification must not turn it on in a browser build unnoticed.
#[cfg(all(feature = "ssr", target_arch = "wasm32"))]
compile_error!(
    "a2ui-leptos's `ssr` feature is native only: with it, Leptos builds no event handler, so \
     `mount_surface` cannot work; run `cargo tree -e features -i a2ui-leptos` to find who enables it"
);

mod a11y;
#[cfg(target_arch = "wasm32")]
mod browser;
mod components;
mod error;
mod fallback;
mod frame;
mod host;
mod host_builder;
mod icons;
mod markdown;
mod queue;
mod registry;
mod schedule;
mod style;
mod table;
#[cfg(test)]
mod test_support;
mod timer;
mod url_policy;
mod view;

#[cfg(target_arch = "wasm32")]
pub use browser::{BrowserClock, BrowserUrlOpener};
pub use error::{Error, ErrorKind};
pub use frame::NodeCtx;
pub use host::{Host, HostBuilder, UnmountHandle};
pub use registry::{RenderFn, RendererRegistry};
pub use schedule::MIN_EXPIRE_INTERVAL_MS;
pub use style::STRUCTURAL_CSS;
#[cfg(target_arch = "wasm32")]
pub use style::inject_structural_css;
pub use url_policy::UrlPolicy;
