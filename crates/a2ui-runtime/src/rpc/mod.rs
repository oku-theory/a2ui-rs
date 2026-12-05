//! Calls the renderer makes of the agent, and how each ends.

mod failure;
mod key;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the processor owns the pending calls from Plan 4b Task 4"
    )
)]
mod pending;

pub use failure::CallFailure;
pub(crate) use key::CallKey;
