//! Where a call with no local implementation goes: the agent, through a [`Router`].

use serde_json::Value;

use crate::error::{Error, EvalFailure};
use crate::function::Args;

/// A call the renderer cannot run, as the agent is asked to run it.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct AgentRequest {
    /// The id of the catalog the call resolved to, even when the call named none.
    pub catalog_id: String,
    /// The function name.
    pub name: String,
    /// The resolved arguments; defaults applied when the catalog declares the function.
    pub args: Args,
}

/// How an evaluation asks for a call: a binding may share it, an action never does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// A data binding or check: identical calls on a surface may share one request and answer.
    Reactive,
    /// An action step: every call sends a new request.
    Imperative,
}

/// What the router answered for one call.
#[non_exhaustive]
#[derive(Debug)]
pub enum Routed {
    /// The agent has not answered; the call's value is `null` until it does.
    Pending,
    /// The agent's answer, already known.
    Value(Value),
    /// The call failed.
    Failed {
        /// Why; the evaluation reports it as one error.
        error: Error,
        /// Whether an earlier report already covers this failure, so the evaluation adds none.
        reported: bool,
    },
}

/// Sends the calls an evaluation cannot run to the agent.
///
/// The evaluator is synchronous: a router answers at once, with [`Routed::Pending`] when the
/// agent has not. It is asked once per call, never from a template part.
pub trait Router {
    /// What becomes of `request`, evaluated in `mode`.
    fn agent_call(&mut self, request: AgentRequest, mode: Mode) -> Routed;
}

/// The router of an evaluation with no agent: every call it is asked for fails.
pub(super) struct NoRoute;

impl Router for NoRoute {
    fn agent_call(&mut self, request: AgentRequest, _: Mode) -> Routed {
        Routed::Failed {
            error: not_routed(&request.name),
            reported: false,
        }
    }
}

/// The error of the function `name`, which nothing can run.
pub(crate) fn not_routed(name: &str) -> Error {
    EvalFailure::NotRouted { name: name.into() }.into()
}
