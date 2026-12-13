//! Leptos renderer for A2UI v1.0 surfaces.
//!
//! The crate renders the node tree an `a2ui-runtime` processor resolves, in the browser, with
//! Leptos in client-side rendering. Browser-only code is built for `wasm32` targets alone, so the
//! crate also builds, and its reactive parts are tested, natively.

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
