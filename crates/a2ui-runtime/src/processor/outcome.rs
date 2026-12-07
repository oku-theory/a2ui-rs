//! What handling a message produced: messages to send, calls that ended, errors to report.

use serde_json::Value;

use super::ChangeSet;
use crate::error::Error;
use crate::message::RendererMessage;
use crate::rpc::CallFailure;

/// What handling a message produced; later versions add fields.
#[non_exhaustive]
#[derive(Debug, Default)]
pub struct Outcome {
    /// The messages the host sends the agent, in order.
    pub outbound: Vec<RendererMessage>,
    /// The calls to the agent that ended, in the order they ended.
    pub settled: Vec<Settled>,
    /// The errors the host reports to the agent, as `RendererMessage::error`.
    pub errors: Vec<Error>,
    /// What changed since the host last took the changes: nodes, data paths and surfaces.
    pub changes: ChangeSet,
}

/// A call to the agent that ended, with its value or why it failed.
#[non_exhaustive]
#[derive(Debug)]
pub struct Settled {
    /// The id the call was sent under.
    pub function_call_id: String,
    /// The surface the call was made for.
    pub surface_id: String,
    /// The agent's value, or the failure that ended the call.
    pub result: Result<Value, CallFailure>,
}

impl Outcome {
    /// Appends everything `other` produced after what this outcome holds, in order.
    pub fn merge(&mut self, other: Outcome) {
        self.outbound.extend(other.outbound);
        self.settled.extend(other.settled);
        self.errors.extend(other.errors);
        self.changes.merge(other.changes);
    }
}

#[cfg(test)]
#[path = "outcome_tests.rs"]
mod tests;
