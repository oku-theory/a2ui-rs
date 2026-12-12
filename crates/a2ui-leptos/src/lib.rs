//! Leptos renderer for A2UI v1.0 surfaces.
//!
//! The crate renders the node tree an `a2ui-runtime` processor resolves, in the browser, with
//! Leptos in client-side rendering. Browser-only code is built for `wasm32` targets alone, so the
//! crate also builds, and its reactive parts are tested, natively.

#[cfg(target_arch = "wasm32")]
mod browser;
mod error;
mod host;
mod host_builder;
mod queue;
mod schedule;
mod table;
#[cfg(test)]
mod test_support;
mod timer;
mod view;

#[cfg(target_arch = "wasm32")]
pub use browser::{BrowserClock, BrowserUrlOpener};
pub use error::{Error, ErrorKind};
pub use host::{Host, HostBuilder, UnmountHandle};
pub use schedule::MIN_EXPIRE_INTERVAL_MS;
