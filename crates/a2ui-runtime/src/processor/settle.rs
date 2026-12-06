//! How a call to the agent ends: its answer, a deadline, a cancellation or a disposal.

use serde_json::{Map, Value};

use super::rpc::Ended;
use super::{MessageProcessor, Outcome, Settled};
use crate::error::{Error, ProcessFailure};
use crate::message::AgentFunctionResponse;
use crate::rpc::CallFailure;

impl MessageProcessor {
    /// Sends the agent an imperative call under `id`, outside any action.
    ///
    /// The call times out `timeout_ms` after now, else after the default of
    /// [`MessageProcessor::with_default_timeout_ms`]. A call that cannot be sent is not an error:
    /// the outcome settles it with `NO_LISTENER` (routing is off) or `DISPOSED`.
    ///
    /// # Errors
    ///
    /// An `IntegrityError` when the processor holds no surface `surface_id`; a validation error
    /// ([`Error::is_duplicate_call_id`]) when a call in flight holds `id`, which stays in flight
    /// and is never settled by this refusal; a `StateLimit` error
    /// when [`StateLimits::max_pending_calls`](crate::StateLimits::max_pending_calls) calls
    /// already wait for the agent.
    pub fn call_agent(
        &mut self,
        surface_id: &str,
        id: &str,
        call: &Map<String, Value>,
        timeout_ms: Option<u64>,
    ) -> Result<Outcome, Error> {
        if !self.surfaces.contains_key(surface_id) {
            return Err(Error::from(ProcessFailure::SurfaceNotFound {
                id: surface_id.into(),
            })
            .with_surface(surface_id));
        }
        let mut outcome = Outcome::default();
        if let Some(failure) = self.calls.unavailable() {
            outcome.settled.push(settled(id, surface_id, Err(failure)));
            return Ok(outcome);
        }
        if self.calls.holds(id) {
            return Err(
                Error::from(ProcessFailure::DuplicateCallId { id: id.into() })
                    .with_surface(surface_id)
                    .with_function_call(id),
            );
        }
        self.calls.at(self.clock.now_ms());
        let deadline = self.calls.deadline(timeout_ms);
        self.calls
            .register(id, surface_id, deadline)
            .map_err(|error| error.with_surface(surface_id))?;
        outcome
            .outbound
            .push(crate::message::RendererMessage::call_agent_function(
                surface_id, id, call,
            ));
        Ok(outcome)
    }

    /// Ends every call in flight for `surface_id` with `CANCELLED`, reporting no error.
    ///
    /// Runs waiting on those calls are dropped without an answer.
    pub fn cancel_surface_calls(&mut self, surface_id: &str) -> Outcome {
        let mut outcome = Outcome::default();
        for id in self.calls.on_surface(surface_id) {
            self.end(
                &id,
                cancelled("The surface's calls were cancelled"),
                &mut outcome,
            );
        }
        self.calls.forget_answers(surface_id);
        self.drop_runs(Some(surface_id));
        outcome
    }

    /// Ends every call in flight with `CANCELLED` and refuses every later one with `DISPOSED`.
    pub fn dispose(&mut self) -> Outcome {
        let mut outcome = Outcome::default();
        for (id, _) in self.calls.all() {
            self.end(&id, cancelled("The renderer was disposed"), &mut outcome);
        }
        self.calls.dispose();
        self.drop_runs(None);
        outcome
    }

    /// Ends every call whose deadline has come with `TIMEOUT`, reporting no error.
    ///
    /// A run waiting on such a call is answered with `EXECUTION_ERROR`.
    ///
    /// A timed out call is not cached: a binding that asks for it again, on any
    /// [`Pass`](super::Pass), sends a new call. The host calls this when
    /// [`MessageProcessor::next_deadline_ms`] comes, and backs off before it evaluates the
    /// binding again, or the agent is asked once per evaluation.
    pub fn expire(&mut self) -> Outcome {
        let mut outcome = Outcome::default();
        for id in self.calls.expired(self.clock.now_ms()) {
            let failure =
                CallFailure::new(CallFailure::TIMEOUT, "The agent did not answer in time");
            self.end(&id, (failure, Ended::Failed), &mut outcome);
        }
        outcome
    }

    /// The earliest time, in milliseconds, a call in flight expires.
    pub fn next_deadline_ms(&self) -> Option<u64> {
        self.calls.next_deadline()
    }

    /// Settles the call `response` answers; an id no call in flight holds is ignored.
    ///
    /// A failed answer also reports one `EXPRESSION_ERROR` carrying the call id.
    pub(super) fn settle_response(&mut self, response: &AgentFunctionResponse) -> Outcome {
        let id = response.function_call_id();
        let result = match response.result() {
            Ok(value) => Ok(value.clone()),
            Err((code, message)) => Err(CallFailure::new(code, message)),
        };
        let mut outcome = Outcome::default();
        let ended = if result.is_ok() {
            Ended::Answered
        } else {
            Ended::Failed
        };
        let Some(surface) = self.calls.settle(id, result.clone()) else {
            return outcome;
        };
        if let Err(failure) = &result {
            outcome.errors.push(
                failure
                    .error()
                    .with_function_call(id)
                    .with_surface(&surface),
            );
        }
        outcome.settled.push(settled(id, &surface, result));
        self.wake_runs(id, ended, &mut outcome);
        outcome
    }

    /// Ends call `id` with `failure`, caching nothing, and wakes the runs waiting on it.
    fn end(&mut self, id: &str, (failure, ended): (CallFailure, Ended), outcome: &mut Outcome) {
        if let Some(surface) = self.calls.end(id) {
            outcome.settled.push(settled(id, &surface, Err(failure)));
            self.wake_runs(id, ended, outcome);
        }
    }
}

/// The failure of a call whose surface or caller went away, with how its runs end.
fn cancelled(message: &str) -> (CallFailure, Ended) {
    (
        CallFailure::new(CallFailure::CANCELLED, message),
        Ended::Dropped,
    )
}

/// `id` ended on `surface` with `result`.
pub(super) fn settled(id: &str, surface: &str, result: Result<Value, CallFailure>) -> Settled {
    Settled {
        function_call_id: id.to_owned(),
        surface_id: surface.to_owned(),
        result,
    }
}

#[cfg(test)]
#[path = "settle_tests.rs"]
mod tests;
