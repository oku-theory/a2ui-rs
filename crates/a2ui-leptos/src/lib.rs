//! Leptos renderer for A2UI v1.0 surfaces.
//!
//! The crate renders the node tree an `a2ui-runtime` processor resolves, in the browser, with
//! Leptos in client-side rendering. Browser-only code is built for `wasm32` targets alone, so the
//! crate also builds, and its reactive parts are tested, natively.

mod error;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the host (plan 6 T8) is the first caller of the node table"
    )
)]
mod table;
#[cfg(test)]
mod test_support;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the host (plan 6 T8) is the first caller of the change copy"
    )
)]
mod view;

pub use error::{Error, ErrorKind};
