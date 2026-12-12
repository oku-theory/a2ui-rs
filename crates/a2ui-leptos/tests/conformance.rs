//! The adapter and accessibility conformance suites: loader, comparator and drift gate.
//!
//! Native until the browser runner that drives a mounted surface lands with the host (plan 6
//! T8) and the first renderers (T11); every case is in `support/skips.toml` until then.
#![cfg(not(target_arch = "wasm32"))]

mod support;
