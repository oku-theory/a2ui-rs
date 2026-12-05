//! Answers the agent's `callRendererFunction`, parking a call whose arguments wait for it.

use serde_json::Value;

use super::{MessageProcessor, Outcome};
use crate::catalog::AllowedCallers;
use crate::data::DataModel;
use crate::error::{Error, ErrorCode, EvalFailure, ProcessFailure};
use crate::evaluate::{Called, Evaluator, Request, Scope};
use crate::message::{CallRendererFunction, RendererMessage};
use crate::quoted::Quoted;

/// The protocol version a catalog must declare to run the agent's calls.
const PROTOCOL_VERSION: &str = "1.0";

/// The code and message a call is answered with when it did not return a value.
type Refusal = (ErrorCode, String);

/// A `callRendererFunction` whose arguments wait for the agent.
#[derive(Debug)]
pub(super) struct Run {
    /// The call to answer.
    call: CallRendererFunction,
    /// Whether the call runs inside a user gesture.
    user_activation: bool,
    /// The ids of the calls to the agent it waits for.
    waits: Vec<String>,
}

/// How a call to the agent a run waits for ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ended {
    /// The agent answered with a value.
    Answered,
    /// The agent answered with an error, or the call timed out.
    Failed,
    /// The surface went away, or the processor was disposed: nobody is left to answer.
    Dropped,
}

/// What one attempt at a call gave.
enum Attempt {
    /// The call has its answer.
    Done(Result<Value, Refusal>),
    /// The call waits for the calls to the agent with these ids.
    Parked(Vec<String>),
}

impl MessageProcessor {
    /// Answers `call`, or parks it until the calls its arguments wait for end.
    pub(super) fn call_renderer_function(
        &mut self,
        call: &CallRendererFunction,
        user_activation: bool,
    ) -> Outcome {
        let mut outcome = Outcome::default();
        match self.attempt(call, user_activation, &mut outcome.outbound) {
            Attempt::Done(result) => outcome.outbound.push(response(call, result)),
            Attempt::Parked(waits) => self.park(call, user_activation, waits),
        }
        outcome
    }

    /// Resumes the runs waiting for call `id`, which ended as `ended`.
    pub(super) fn wake_runs(&mut self, id: &str, ended: Ended, outcome: &mut Outcome) {
        let (waiting, others): (Vec<Run>, Vec<Run>) = std::mem::take(&mut self.runs)
            .into_iter()
            .partition(|run| run.waits.iter().any(|wait| wait == id));
        self.runs = others;
        for mut run in waiting {
            match ended {
                Ended::Dropped => {}
                Ended::Failed => outcome.outbound.push(response(&run.call, Err(execution()))),
                Ended::Answered => {
                    run.waits.retain(|wait| wait != id);
                    if run.waits.is_empty() {
                        self.resume(run, outcome);
                    } else {
                        self.runs.push(run);
                    }
                }
            }
        }
        self.wake_actions(id, ended, outcome);
    }

    /// Drops the runs on `surface`, or all of them when it is `None`.
    ///
    /// A run without a surface belongs to no surface: only `None` drops it.
    pub(super) fn drop_runs(&mut self, surface: Option<&str>) {
        self.runs
            .retain(|run| surface.is_some_and(|id| run.call.surface_id.as_deref() != Some(id)));
        self.drop_actions(surface);
    }

    /// Runs `run` again now that the calls it waited for have answered.
    fn resume(&mut self, run: Run, outcome: &mut Outcome) {
        match self.attempt(&run.call, run.user_activation, &mut outcome.outbound) {
            Attempt::Done(result) => outcome.outbound.push(response(&run.call, result)),
            Attempt::Parked(waits) => self.park(&run.call, run.user_activation, waits),
        }
    }

    /// Keeps `call` until the calls in `waits` end.
    fn park(&mut self, call: &CallRendererFunction, user_activation: bool, waits: Vec<String>) {
        self.runs.push(Run {
            call: call.clone(),
            user_activation,
            waits,
        });
    }

    /// Forgets the calls an attempt sent that nothing waits for: they never reach the agent.
    pub(super) fn abandon(
        &mut self,
        out: &mut Vec<RendererMessage>,
        start: usize,
        sent: &[String],
    ) {
        out.truncate(start);
        for id in sent {
            self.calls.end(id);
        }
    }

    /// Checks `call` in the order the protocol answers it, then runs it.
    ///
    /// Calls its arguments send to the agent go to `out`.
    fn attempt(
        &mut self,
        call: &CallRendererFunction,
        user_activation: bool,
        out: &mut Vec<RendererMessage>,
    ) -> Attempt {
        self.calls.at(self.clock.now_ms());
        let start = out.len();
        let name = call.function_name();
        let empty = DataModel::default();
        let surface = match &call.surface_id {
            Some(id) => match self.surfaces.get(id) {
                Some(surface) => Some(surface),
                None => return refused(format!("Surface not found: {}", Quoted::new(id))),
            },
            None => None,
        };
        let Some(catalog) = self.catalogs.get(call.catalog_id()) else {
            return refused(format!(
                "Catalog not found: {}",
                Quoted::new(call.catalog_id())
            ));
        };
        if catalog.protocol_version() != PROTOCOL_VERSION {
            return refused(format!(
                "catalog '{}' protocol version '{}' does not match message protocol version",
                Quoted::new(catalog.id()),
                Quoted::new(catalog.protocol_version()),
            ));
        }
        let declared = catalog.function(name);
        let bound = declared.and(self.functions.implementation(catalog.id(), name));
        let (Some(function), Some(implementation)) = (declared, bound) else {
            return refused(format!("Function not found: {}", Quoted::new(name)));
        };
        if function.allowed_callers() == AllowedCallers::RendererOnly {
            return refused(format!(
                "Function '{}' cannot be called by agent (allowedCallers is rendererOnly).",
                Quoted::new(name),
            ));
        }
        let scope = match surface {
            Some(surface) => Scope::new(surface.id(), surface.catalog_id(), surface.data_model()),
            None => Scope::new("", None, &empty),
        }
        .with_user_activation(user_activation);
        let request = Request {
            catalog,
            function,
            implementation,
            args: call.args().and_then(Value::as_object),
        };
        let mut router = self.calls.router(scope.surface_id(), out);
        let called = Evaluator::new(&self.catalogs, &self.functions).call_function(
            &request,
            &scope,
            &mut router,
        );
        let sent = router.sent().to_vec();
        let waits = router.into_waits();
        let attempt = match called {
            Called::Done(value) => Attempt::Done(Ok(value)),
            Called::Pending => Attempt::Parked(waits),
            Called::Invalid(error) => refused(format!(
                "Invalid arguments for function '{}': {error}",
                Quoted::new(name)
            )),
            Called::Args(error) if error.is_index_outside_template() => {
                Attempt::Done(Err((ErrorCode::ExecutionError, error.to_string())))
            }
            Called::Args(_) | Called::Failed => Attempt::Done(Err(execution())),
        };
        let limit = self.state_limits.max_pending_calls();
        let attempt = match attempt {
            Attempt::Parked(_) if self.parked() >= limit => {
                let error: Error = ProcessFailure::StateLimit {
                    what: "pending calls",
                    limit,
                }
                .into();
                Attempt::Done(Err((error.code(), error.to_string())))
            }
            other => other,
        };
        if matches!(attempt, Attempt::Done(_)) {
            self.abandon(out, start, &sent);
        }
        attempt
    }
}

/// An attempt that ended in `INVALID_FUNCTION_CALL` with `message`.
fn refused(message: String) -> Attempt {
    Attempt::Done(Err((ErrorCode::InvalidFunctionCall, message)))
}

/// The refusal of a function that failed while running.
fn execution() -> Refusal {
    (
        ErrorCode::ExecutionError,
        EvalFailure::Execution.to_string(),
    )
}

/// The `rendererFunctionResponse` answering `call` with `result`.
fn response(call: &CallRendererFunction, result: Result<Value, Refusal>) -> RendererMessage {
    let id = &call.function_call_id;
    match result {
        Ok(value) => RendererMessage::renderer_function_response(id, Ok(value)),
        Err((code, message)) => {
            RendererMessage::renderer_function_response(id, Err((code.as_str(), &message)))
        }
    }
}

#[cfg(test)]
#[path = "rpc_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "rpc_runs_tests.rs"]
mod runs_tests;
