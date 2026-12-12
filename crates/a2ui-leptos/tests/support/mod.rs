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
pub mod runner;
#[cfg(not(target_arch = "wasm32"))]
pub mod skips;
pub mod view_tree;
