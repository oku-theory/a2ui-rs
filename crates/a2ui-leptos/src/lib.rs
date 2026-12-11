//! Leptos renderer for A2UI v1.0 surfaces.
//!
//! The crate renders the node tree an `a2ui-runtime` processor resolves, in the browser, with
//! Leptos in client-side rendering. Browser-only code is built for `wasm32` targets alone, so the
//! crate also builds, and its reactive parts are tested, natively.
