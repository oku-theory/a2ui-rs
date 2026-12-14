//! The conformance harness: the vendored suites, the run and skip lists, and their checks.

pub mod a11y;
pub mod aria;
#[cfg(target_arch = "wasm32")]
pub mod controls;
#[cfg(target_arch = "wasm32")]
pub mod dom_snapshot;
#[cfg(not(target_arch = "wasm32"))]
pub mod drift;
pub mod effects;
#[cfg(target_arch = "wasm32")]
pub mod executor;
#[cfg(any(target_arch = "wasm32", feature = "ssr"))]
pub mod golden;
#[cfg(any(target_arch = "wasm32", feature = "ssr"))]
pub mod host;
#[cfg(target_arch = "wasm32")]
pub mod parity;
pub mod runner;
#[cfg(not(target_arch = "wasm32"))]
pub mod skips;
pub mod view_tree;
