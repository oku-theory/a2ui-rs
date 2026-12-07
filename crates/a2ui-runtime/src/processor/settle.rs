//! How a call to the agent ends: its answer, a deadline, a cancellation or a disposal.

use serde_json::{Map, Value};

use super::nodes::Source;
use super::rpc::Ended;
use super::{MessageProcessor, Outcome, Pass, Settled};
use crate::error::{Error, ProcessFailure};
use crate::message::AgentFunctionResponse;
use crate::node::Touched;
use crate::rpc::{CallFailure, CallKey};

impl MessageProcessor {
    /// Sends the agent an imperative call under `id`, outside any action.
    ///
    /// The call times out `timeout_ms` after now, else after the default of
    /// [`MessageProcessor::with_default_timeout_ms`]. A call that cannot be sent is not an error:
    /// the outcome settles it with `NO_LISTENER` (routing is off) or `DISPOSED`.
    /// A call that succeeds also delivers what a failed batch carried
    /// ([`MessageProcessor::handle_batch`]).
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
        let outcome = self.send_call(surface_id, id, call, timeout_ms)?;
        Ok(self.carried(outcome))
    }

    fn send_call(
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
    /// Runs waiting on those calls are dropped without an answer. The outcome also delivers what
    /// a failed batch carried ([`MessageProcessor::handle_batch`]).
    pub fn cancel_surface_calls(&mut self, surface_id: &str) -> Outcome {
        let outcome = self.cancel_calls(surface_id);
        self.carried(outcome)
    }

    /// Ends the calls of `surface_id` as [`MessageProcessor::cancel_surface_calls`] does, within
    /// a message: what a failed batch carried is not delivered.
    pub(super) fn cancel_calls(&mut self, surface_id: &str) -> Outcome {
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
    ///
    /// The outcome also delivers what a failed batch carried ([`MessageProcessor::handle_batch`]).
    pub fn dispose(&mut self) -> Outcome {
        let mut outcome = Outcome::default();
        for (id, _) in self.calls.all() {
            self.end(&id, cancelled("The renderer was disposed"), &mut outcome);
        }
        self.calls.dispose();
        self.drop_runs(None);
        self.carried(outcome)
    }

    /// Ends every call whose deadline has come with `TIMEOUT`, reporting no error.
    ///
    /// A run waiting on such a call is answered with `EXECUTION_ERROR`. The outcome also delivers
    /// what a failed batch carried ([`MessageProcessor::handle_batch`]).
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
        self.carried(outcome)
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
        let key = self.calls.key_of(id);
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
        if let Some(key) = key {
            self.refresh_settled(&surface, &key, &mut outcome);
        }
        self.wake_runs(id, ended, &mut outcome);
        outcome
    }

    /// Reads again the nodes of `surface` that hold the call `key`, which has just settled.
    ///
    /// A failed answer is read as it is cached and reported once already, so it sends no call
    /// again. The answer is final, so a refresh the tree refuses (a template the answer makes
    /// unparsable, the node limit) cannot undo it: the error joins the outcome and the nodes keep
    /// their last props. A call that ends without an answer (timeout, cancellation) caches
    /// nothing and refreshes no node: reading it again would send it anew at once, so the nodes
    /// stay pending and the change set holds no `Updated` for them until another write reads them.
    fn refresh_settled(&mut self, surface: &str, key: &CallKey, outcome: &mut Outcome) {
        let nodes = match self.trees.get(surface) {
            Some(tree) if self.with_nodes => tree.waiting_on(key),
            _ => return,
        };
        if nodes.is_empty() {
            return;
        }
        let touched = Touched {
            components: Vec::new(),
            nodes,
        };
        match self.prepare_nodes(Source::Stored(surface), None, &touched, Pass::Again) {
            Ok(prepared) => outcome.merge(self.commit_nodes(surface, prepared)),
            Err(error) => outcome.errors.push(error.with_surface(surface)),
        }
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
