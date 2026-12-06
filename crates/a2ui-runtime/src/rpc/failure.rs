//! How a call to the agent failed: a code and an escaped message.

use crate::error::{Error, EvalFailure};
use crate::quoted::Quoted;

/// Why a call to the agent did not return a value.
///
/// The code is one of the associated constants when the renderer ended the call, else the code
/// the agent answered with. The message is agent text: escaped and capped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallFailure {
    code: String,
    message: Quoted,
}

impl CallFailure {
    /// The code of a call whose deadline passed.
    pub const TIMEOUT: &'static str = "TIMEOUT";
    /// The code of a call ended because its surface or caller went away.
    pub const CANCELLED: &'static str = "CANCELLED";
    /// The code of a call refused or ended because the processor was disposed.
    pub const DISPOSED: &'static str = "DISPOSED";
    /// The code of a call whose id an earlier call already holds.
    pub const DUPLICATE: &'static str = "DUPLICATE";
    /// The code of a call made while the host has no agent to send to.
    pub const NO_LISTENER: &'static str = "NO_LISTENER";

    /// A failure with `code` and `message`; the message is escaped and capped.
    pub fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.to_owned(),
            message: Quoted::new(message),
        }
    }

    /// The failure's code, such as [`CallFailure::TIMEOUT`] or the agent's own.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// The failure's message, escaped and capped.
    pub fn message(&self) -> &str {
        self.message.as_str()
    }

    /// This failure as the `EXPRESSION_ERROR` of a binding whose call it ended.
    pub(crate) fn error(&self) -> Error {
        EvalFailure::Agent {
            code: Quoted::new(&self.code),
            message: self.message.clone(),
        }
        .into()
    }
}

#[cfg(test)]
#[path = "failure_tests.rs"]
mod tests;
