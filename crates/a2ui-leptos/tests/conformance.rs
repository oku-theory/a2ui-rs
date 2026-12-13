//! The adapter and accessibility conformance suites, natively: loader, comparator and drift gate.
//!
//! The cases themselves run in the browser (`tests/browser.rs`); this target checks that the
//! suites read, and that every case is either in `RUN` or skipped with a reason.
#![cfg(not(target_arch = "wasm32"))]

mod support;
