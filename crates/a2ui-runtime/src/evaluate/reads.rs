//! What an evaluation depended on: the paths it read and the calls it asked for.

use std::collections::BTreeSet;

use super::AgentRequest;
use crate::pointer::Pointer;
use crate::rpc::CallKey;

/// The paths read and the calls asked for so far, each kept once.
#[derive(Default)]
pub(super) struct Seen {
    reads: BTreeSet<Pointer>,
    calls: BTreeSet<CallKey>,
}

impl Seen {
    /// Records a read of `path`, absolute, whether or not it holds a value.
    pub(super) fn read(&mut self, path: &Pointer) {
        self.reads.insert(path.clone());
    }

    /// Records that the router was asked for `request`.
    pub(super) fn call(&mut self, request: &AgentRequest) {
        self.calls.insert(CallKey::of(request));
    }

    /// The reads and the calls, each sorted.
    pub(super) fn into_parts(self) -> (Vec<Pointer>, Vec<CallKey>) {
        (
            self.reads.into_iter().collect(),
            self.calls.into_iter().collect(),
        )
    }
}

#[cfg(test)]
#[path = "reads_tests.rs"]
mod tests;
