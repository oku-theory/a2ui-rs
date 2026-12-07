//! The router that records the calls a refresh wants, so a refused message sends none.

use std::collections::BTreeSet;

use super::{CallFailure, CallKey, PendingCalls};
use crate::error::ProcessFailure;
use crate::evaluate::{AgentRequest, Mode, Routed, Router};

/// The [`Router`] of one surface that records the calls it would send, changing nothing.
///
/// A recorded call counts against the cap on calls in flight, and one wanted twice is recorded
/// once, so what [`PendingCalls::send`] sends later is what a real router would have sent.
///
/// It treats every call as [`Mode::Reactive`], ignoring the mode it is given: [`SurfaceRouter`]
/// sends an imperative call uncached and unshared, so a caller that asks for one here would see
/// it deduplicated. Node bindings only ever ask reactively.
pub(crate) struct Recorder<'a> {
    calls: &'a PendingCalls,
    surface: &'a str,
    wanted: Vec<(CallKey, AgentRequest)>,
    /// The keys of `wanted`, to find a call asked for twice without a scan.
    asked: BTreeSet<CallKey>,
    /// Whether a cached failure stays the answer, as on a re-read binding, not a call to send again.
    keeping: bool,
}

impl<'a> Recorder<'a> {
    /// A recorder of the calls `surface` wants, reading `calls`.
    pub(super) fn new(calls: &'a PendingCalls, surface: &'a str) -> Self {
        Self {
            calls,
            surface,
            wanted: Vec::new(),
            asked: BTreeSet::new(),
            keeping: false,
        }
    }
}

impl Recorder<'_> {
    /// This recorder answering a cached failure with that failure, already reported.
    pub(crate) fn keeping_failures(self) -> Self {
        Self {
            keeping: true,
            ..self
        }
    }

    /// The calls recorded so far, in the order they were asked for.
    pub(crate) fn into_wanted(self) -> Vec<(CallKey, AgentRequest)> {
        self.wanted
    }
}

impl Router for Recorder<'_> {
    fn agent_call(&mut self, request: AgentRequest, _: Mode) -> Routed {
        if let Some(failure) = self.calls.unavailable() {
            let naming = CallFailure::new(
                failure.code(),
                &format!("{} for function '{}'", failure.message(), request.name),
            );
            return Routed::Failed {
                error: naming.error(),
                reported: false,
            };
        }
        let key = CallKey::of(&request);
        let slot = (self.surface.to_owned(), key.clone());
        // A cached failure is dropped when the call is sent, so it counts as no answer here.
        match self.calls.cache.get(&slot) {
            Some((_, Ok(value))) => return Routed::Value(value.clone()),
            Some((_, Err(failure))) if self.keeping => {
                return Routed::Failed {
                    error: failure.error(),
                    reported: true,
                };
            }
            Some((_, Err(_))) | None => {}
        }
        if self.calls.shared.contains_key(&slot) || self.asked.contains(&key) {
            return Routed::Pending;
        }
        if self.calls.is_full(self.wanted.len()) {
            return Routed::Failed {
                error: ProcessFailure::StateLimit {
                    what: "pending calls",
                    limit: self.calls.max_pending,
                }
                .into(),
                reported: false,
            };
        }
        self.asked.insert(key.clone());
        self.wanted.push((key, request));
        Routed::Pending
    }
}

#[cfg(test)]
#[path = "recorder_tests.rs"]
mod tests;
