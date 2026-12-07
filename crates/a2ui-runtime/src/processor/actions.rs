//! Fires actions: runs each step of an event or function call, parking on the agent's calls.

use serde_json::Value;

use super::rpc::Ended;
use super::{MessageProcessor, Outcome};
use crate::action::run::ActionRun;
use crate::action::{Action, ActionScope, Gesture};
use crate::error::{BadIdentifierSnafu, Error, ProcessFailure};
use crate::evaluate::{Evaluation, Evaluator, Scope};
use crate::ident::is_identifier;
use crate::message::RendererMessage;
use crate::pointer::Pointer;
use crate::rpc::CallFailure;

/// What running one step gave.
enum Stepped {
    /// The step's value, and the data model writes its functions asked for.
    Done(Value, Vec<(Pointer, Value)>),
    /// The step waits for calls the agent has not answered, with the writes of the completed calls.
    Waiting(Vec<(Pointer, Value)>),
    /// The step failed, with these errors to report and the writes of the calls that completed.
    Failed(Vec<Error>, Vec<(Pointer, Value)>),
    /// The surface went away: nobody is left to report to.
    Gone,
}

impl MessageProcessor {
    /// Fires `action` for component `source_component_id` of surface `surface_id`.
    ///
    /// An event resolves its `userMessage`, then each `context` entry in document order (the
    /// order the JSON object lists them in), one at a time: an entry that calls the agent holds
    /// back the next. Every call is imperative, so none is shared or reused; two identical calls
    /// send two requests. Once every entry resolved, `outbound` holds the action message. A function call
    /// runs its call and drops a local result; an agent's call sends `callAgentFunction` and the
    /// run ends on the answer.
    ///
    /// Data writes a step's functions ask for are applied once the step ends, each refreshing the
    /// nodes that read it. The node changes that causes stay queued for the next drain
    /// ([`MessageProcessor::take_changes`]), not in `Outcome::changes`; a refresh that is refused
    /// (a node limit, a template error) undoes its write and fails the step. The writes before it
    /// stay, those after it are not applied. Data paths written this way are never reported. A step that
    /// fails stops the run, which reports once and sends nothing more; the writes of earlier steps stay,
    /// and so do those of the failing step's calls that completed (a function that fails drops
    /// its own).
    /// A local function that fails is an `EXECUTION_ERROR` carrying the surface id; a call to
    /// the agent that fails is an `EXPRESSION_ERROR` carrying the call id; a malformed action,
    /// or an event message that is not text, is `INVALID_ACTION`. A run waiting on the agent is
    /// dropped with its surface; one that would pass
    /// [`StateLimits::max_pending_calls`](crate::StateLimits::max_pending_calls) is
    /// `STATE_LIMIT`. A function that runs in a step waiting for the agent runs again when the
    /// step resumes.
    ///
    /// A call that succeeds also delivers what a failed batch carried
    /// ([`MessageProcessor::handle_batch`]).
    ///
    /// # Errors
    ///
    /// An `IntegrityError` when the processor holds no surface `surface_id`; a validation error
    /// when a key of the gesture's extensions is not a UAX #31 identifier. Nothing is sent then.
    pub fn dispatch_action(
        &mut self,
        surface_id: &str,
        source_component_id: &str,
        action: &Value,
        scope: ActionScope,
        gesture: Gesture,
    ) -> Result<Outcome, Error> {
        if !self.surfaces.contains_key(surface_id) {
            return Err(Error::from(ProcessFailure::SurfaceNotFound {
                id: surface_id.into(),
            })
            .with_surface(surface_id));
        }
        for key in gesture.extensions.iter().flat_map(|map| map.keys()) {
            if !is_identifier(key) {
                return Err(Error::from(
                    BadIdentifierSnafu {
                        what: "metadata extension",
                        name: key.as_str(),
                    }
                    .build(),
                )
                .with_surface(surface_id));
            }
        }
        let mut outcome = Outcome::default();
        match Action::parse(action) {
            Ok(action) => {
                let run = ActionRun::new(
                    surface_id,
                    source_component_id,
                    action,
                    scope,
                    gesture,
                    self.clock.now_iso8601(),
                );
                self.drive(run, &mut outcome);
            }
            Err(error) => outcome.errors.push(error.with_surface(surface_id)),
        }
        Ok(self.carried(outcome))
    }

    /// Fires `action` as [`MessageProcessor::dispatch_action`] does, for a user gesture.
    ///
    /// # Errors
    ///
    /// As [`MessageProcessor::dispatch_action`].
    pub fn gesture(
        &mut self,
        surface_id: &str,
        source_component_id: &str,
        action: &Value,
        scope: ActionScope,
    ) -> Result<Outcome, Error> {
        self.dispatch_action(
            surface_id,
            source_component_id,
            action,
            scope,
            Gesture::user(),
        )
    }

    /// Resumes the runs waiting for call `id`, which just ended as `ended`.
    ///
    /// The call's result is its entry in `outcome.settled`, pushed just before.
    pub(super) fn wake_actions(&mut self, id: &str, ended: Ended, outcome: &mut Outcome) {
        while let Some(position) = self.actions.iter().position(|run| run.waits_for(id)) {
            let mut run = self.actions.remove(position);
            let result = outcome
                .settled
                .iter()
                .find(|settled| settled.function_call_id == id)
                .map(|settled| settled.result.clone());
            match (ended, result) {
                (Ended::Answered, Some(Ok(value))) => {
                    run.answer(id, value);
                    if run.waits().is_empty() {
                        self.drive(run, outcome);
                    } else {
                        self.actions.insert(position, run);
                    }
                }
                (Ended::Failed, Some(Err(failure))) => {
                    if !outcome
                        .errors
                        .iter()
                        .any(|error| error.function_call_id() == Some(id))
                    {
                        outcome.errors.push(
                            failure
                                .error()
                                .with_function_call(id)
                                .with_surface(run.surface()),
                        );
                    }
                    let held = run.take_held();
                    let surface = run.surface().to_owned();
                    let kept = self.keep_writes(&surface, held, outcome);
                    outcome
                        .errors
                        .extend(kept.map(|e| e.with_surface(&surface)));
                    self.stop(&mut run, outcome);
                }
                _ => self.stop(&mut run, outcome),
            }
        }
    }

    /// Drops the action runs on `surface`, or all of them when it is `None`.
    pub(super) fn drop_actions(&mut self, surface: Option<&str>) {
        self.actions
            .retain(|run| surface.is_some_and(|id| run.surface() != id));
    }

    /// Runs the steps of `run` until it ends, fails or parks.
    fn drive(&mut self, mut run: ActionRun, outcome: &mut Outcome) {
        while let Some(expr) = run.current() {
            match self.step(&mut run, &expr, &mut outcome.outbound) {
                Stepped::Done(value, writes) => {
                    if let Err(error) = self.finish_step(&mut run, value, writes, outcome) {
                        outcome.errors.push(error.with_surface(run.surface()));
                        return;
                    }
                }
                Stepped::Waiting(writes) => {
                    run.hold(writes);
                    self.actions.push(run);
                    return;
                }
                Stepped::Failed(errors, writes) => {
                    let surface = run.surface().to_owned();
                    let kept = self.keep_writes(&surface, writes, outcome);
                    outcome.errors.extend(
                        errors
                            .into_iter()
                            .map(|error| error.for_action().with_surface(&surface)),
                    );
                    outcome
                        .errors
                        .extend(kept.map(|error| error.with_surface(&surface)));
                    return;
                }
                Stepped::Gone => return,
            }
        }
        if let Some(message) = run.message() {
            outcome.outbound.push(message);
        }
    }

    /// Evaluates the current step `expr` of `run`, sending the calls it needs into `out`.
    fn step(
        &mut self,
        run: &mut ActionRun,
        expr: &Value,
        out: &mut Vec<RendererMessage>,
    ) -> Stepped {
        if let Some(error) = run.malformed_entry() {
            return Stepped::Failed(vec![error], Vec::new());
        }
        self.calls.at(self.clock.now_ms());
        let surface_id = run.surface().to_owned();
        let Some(surface) = self.surfaces.get(&surface_id) else {
            return Stepped::Gone;
        };
        let scope = Scope::new(surface.id(), surface.catalog_id(), surface.data_model())
            .at(run.scope().base.clone(), run.scope().index)
            .with_user_activation(run.user_activation())
            .imperative();
        let start = out.len();
        let router = self.calls.router(&surface_id, out);
        let mut replay = run.replay(router);
        let Evaluation {
            value,
            errors,
            pending,
            writes,
            ..
        } = Evaluator::new(&self.catalogs, &self.functions).evaluate_routed(
            expr,
            &scope,
            &mut replay,
        );
        let finished = replay.finish();
        let errors = match (errors.is_empty(), pending, self.check_room()) {
            (true, true, Ok(())) => return Stepped::Waiting(writes),
            (true, true, Err(error)) => vec![error],
            (true, false, _) => return Stepped::Done(value, writes),
            (false, _, _) => errors,
        };
        self.abandon(out, start, &finished.sent);
        for id in run.forget_asks() {
            self.calls.end(&id);
        }
        Stepped::Failed(errors, writes)
    }

    /// Moves `run` past the step that gave `value`, then applies the step's `writes`.
    ///
    /// A value the step may not have, such as a message that is not text, fails before any write.
    /// Each write refreshes the nodes that read it; what the refresh sends or reports joins
    /// `outcome`.
    fn finish_step(
        &mut self,
        run: &mut ActionRun,
        value: Value,
        writes: Vec<(Pointer, Value)>,
        outcome: &mut Outcome,
    ) -> Result<(), Error> {
        run.accept(value)?;
        for (path, written) in writes {
            outcome.merge(self.write_refreshed(run.surface(), &path, &written)?);
        }
        Ok(())
    }

    /// Writes `value` at `path` of `surface` and refreshes the nodes that read it.
    fn write_refreshed(
        &mut self,
        surface: &str,
        path: &Pointer,
        value: &Value,
    ) -> Result<Outcome, Error> {
        let written = self.write_data(surface, path, value)?;
        self.refresh_written(surface, path, written)
    }

    /// Applies `writes` to `surface` after a failed step, giving the first failure.
    ///
    /// The calls that completed before the failure keep their effects, and the nodes that read
    /// them are refreshed; a write whose refresh is refused is undone as a failed write is. The
    /// run stops there.
    fn keep_writes(
        &mut self,
        surface: &str,
        writes: Vec<(Pointer, Value)>,
        outcome: &mut Outcome,
    ) -> Option<Error> {
        let mut first = None;
        for (path, value) in writes {
            match self.write_refreshed(surface, &path, &value) {
                Ok(refreshed) => outcome.merge(refreshed),
                Err(error) => {
                    first.get_or_insert(error);
                }
            }
        }
        first
    }

    /// An error when parking one more run would pass the cap on runs waiting on the agent.
    ///
    /// Counts inbound calls and actions together.
    pub(super) fn check_room(&self) -> Result<(), Error> {
        let limit = self.state_limits.max_pending_calls();
        if self.runs.len() + self.actions.len() >= limit {
            return Err(ProcessFailure::StateLimit {
                what: "pending calls",
                limit,
            }
            .into());
        }
        Ok(())
    }

    /// Ends the calls `run` still waits for, as `CANCELLED`: nothing will use their answers.
    ///
    /// A call a surrounding cancel or expiry also covers is settled here, once.
    fn stop(&mut self, run: &mut ActionRun, outcome: &mut Outcome) {
        for id in run.forget_asks() {
            if let Some(surface) = self.calls.end(&id) {
                let failure = CallFailure::new(
                    CallFailure::CANCELLED,
                    "The action that asked for this call stopped",
                );
                outcome
                    .settled
                    .push(super::settle::settled(&id, &surface, Err(failure)));
            }
        }
    }
}

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "actions_calls_tests.rs"]
mod calls_tests;

#[cfg(test)]
#[path = "actions_replay_tests.rs"]
mod replay_tests;
