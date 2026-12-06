//! One action in progress: the steps it ran, the calls it waits for, and the router that replays them.

use serde_json::{Map, Value};

use super::{Action, ActionScope, Gesture};
use crate::error::{Error, EvalFailure, ProcessFailure};
use crate::evaluate::{AgentRequest, Mode, Routed, Router};
use crate::message::{ActionMessage, RendererMessage};
use crate::pointer::Pointer;
use crate::rpc::SurfaceRouter;

/// What a step's value becomes.
#[derive(Debug, Clone)]
enum Target {
    /// The event's human-readable message.
    UserMessage,
    /// The context entry under this key.
    Context(String),
    /// Nothing: a function call's value is dropped.
    Call,
}

/// One expression of an action, evaluated on its own.
#[derive(Debug)]
struct Step {
    target: Target,
    expr: Value,
}

/// A call to the agent the current step sent, and the agent's answer once it comes.
#[derive(Debug)]
struct Ask {
    request: AgentRequest,
    id: String,
    answer: Option<Value>,
}

/// An action that fired and has steps left to run.
///
/// A step that waits for the agent is evaluated again once its calls answer; its asks are kept,
/// so a request already sent is matched with its answer instead of being sent twice, and two
/// identical requests of one step are still two calls.
#[derive(Debug)]
pub(crate) struct ActionRun {
    surface: String,
    component: String,
    /// The event's name; none for a function call.
    name: Option<String>,
    steps: Vec<Step>,
    cursor: usize,
    user_message: Option<String>,
    context: Map<String, Value>,
    scope: ActionScope,
    gesture: Gesture,
    asks: Vec<Ask>,
    /// What the calls that completed in the last pass of the waiting step asked to write.
    held: Vec<(Pointer, Value)>,
    /// When the action was dispatched.
    timestamp: String,
}

/// Whether `value` holds an object key a single `@` starts that no directive owns.
///
/// `@path` and `@call` are the directives; `@@` escapes a literal key.
fn reserved_key(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.iter().any(|(key, value)| {
            let single = key
                .strip_prefix('@')
                .is_some_and(|rest| !rest.starts_with('@'));
            (single && key != "@path" && key != "@call") || reserved_key(value)
        }),
        Value::Array(items) => items.iter().any(reserved_key),
        _ => false,
    }
}

impl ActionRun {
    /// The run of `action`, fired by `component` of `surface` in `scope`.
    pub(crate) fn new(
        surface: &str,
        component: &str,
        action: Action,
        scope: ActionScope,
        gesture: Gesture,
        timestamp: String,
    ) -> Self {
        let (name, steps) = match action {
            Action::Event {
                name,
                user_message,
                context,
            } => {
                let message = user_message.map(|expr| Step {
                    target: Target::UserMessage,
                    expr,
                });
                let entries = context.into_iter().map(|(key, expr)| Step {
                    target: Target::Context(key),
                    expr,
                });
                (Some(name), message.into_iter().chain(entries).collect())
            }
            Action::Function(call) => (
                None,
                vec![Step {
                    target: Target::Call,
                    expr: Value::Object(call),
                }],
            ),
        };
        Self {
            surface: surface.to_owned(),
            component: component.to_owned(),
            name,
            steps,
            cursor: 0,
            user_message: None,
            context: Map::new(),
            scope,
            gesture,
            asks: Vec::new(),
            held: Vec::new(),
            timestamp,
        }
    }

    /// The surface the action fired on.
    pub(crate) fn surface(&self) -> &str {
        &self.surface
    }

    /// Where the component sits.
    pub(crate) fn scope(&self) -> &ActionScope {
        &self.scope
    }

    /// Whether a user gesture fired the action.
    pub(crate) fn user_activation(&self) -> bool {
        self.gesture.user_activation
    }

    /// The expression of the step to run, or none when every step ran.
    pub(crate) fn current(&self) -> Option<Value> {
        self.steps.get(self.cursor).map(|step| step.expr.clone())
    }

    /// The error of the current step when it is a context entry holding an unknown directive.
    pub(crate) fn malformed_entry(&self) -> Option<Error> {
        let step = self.steps.get(self.cursor)?;
        match &step.target {
            Target::Context(key) if reserved_key(&step.expr) => Some(
                EvalFailure::ContextEntry {
                    key: key.as_str().into(),
                }
                .into(),
            ),
            _ => None,
        }
    }

    /// Takes `value` as the current step's result and moves to the next step.
    ///
    /// # Errors
    ///
    /// An `INVALID_ACTION` error when the event's message resolved to something other than a
    /// string or `null`.
    pub(crate) fn accept(&mut self, value: Value) -> Result<(), Error> {
        let Some(step) = self.steps.get(self.cursor) else {
            return Ok(());
        };
        match &step.target {
            Target::UserMessage => {
                self.user_message = match value {
                    Value::Null => None,
                    Value::String(text) => Some(text),
                    _ => {
                        return Err(ProcessFailure::InvalidAction {
                            reason: "a user message resolves to a string".into(),
                        }
                        .into());
                    }
                };
            }
            Target::Context(key) => {
                self.context.insert(key.clone(), value);
            }
            Target::Call => {}
        }
        self.cursor += 1;
        self.asks.clear();
        self.held.clear();
        Ok(())
    }

    /// The action message once every step ran, stamped with the dispatch time.
    ///
    /// A function call reports nothing.
    pub(crate) fn message(&self) -> Option<RendererMessage> {
        let name = self.name.clone()?;
        Some(RendererMessage::action(&ActionMessage {
            name,
            user_message: self.user_message.clone(),
            surface_id: self.surface.clone(),
            source_component_id: self.component.clone(),
            timestamp: self.timestamp.clone(),
            context: self.context.clone(),
            extensions: self.gesture.extensions.clone(),
        }))
    }

    /// Whether the current step waits for the answer to call `id`.
    pub(crate) fn waits_for(&self, id: &str) -> bool {
        self.asks
            .iter()
            .any(|ask| ask.id == id && ask.answer.is_none())
    }

    /// The ids of the calls the current step still waits for.
    pub(crate) fn waits(&self) -> Vec<String> {
        self.asks
            .iter()
            .filter(|ask| ask.answer.is_none())
            .map(|ask| ask.id.clone())
            .collect()
    }

    /// Holds `writes`, which the waiting step's completed calls asked for, in place of earlier ones.
    ///
    /// The step runs again once its calls answer, so these apply only if it fails; a step that ends otherwise drops them.
    pub(crate) fn hold(&mut self, writes: Vec<(Pointer, Value)>) {
        self.held = writes;
    }

    /// Takes the writes held for the waiting step.
    pub(crate) fn take_held(&mut self) -> Vec<(Pointer, Value)> {
        std::mem::take(&mut self.held)
    }

    /// Records the agent's `value` as the answer to call `id`.
    pub(crate) fn answer(&mut self, id: &str, value: Value) {
        if let Some(ask) = self.asks.iter_mut().find(|ask| ask.id == id) {
            ask.answer = Some(value);
        }
    }

    /// Forgets the current step's asks, giving the ids of those the agent has not answered.
    pub(crate) fn forget_asks(&mut self) -> Vec<String> {
        let waiting = self.waits();
        self.asks.clear();
        waiting
    }

    /// A router for the current step sending through `inner`.
    pub(crate) fn replay<'a>(&'a mut self, inner: SurfaceRouter<'a>) -> Replay<'a> {
        Replay {
            taken: vec![false; self.asks.len()],
            inner,
            asks: &mut self.asks,
        }
    }
}

/// The calls a pass of a step sent.
pub(crate) struct Finished {
    /// The ids of the calls this pass sent.
    pub(crate) sent: Vec<String>,
}

/// The router of one pass over a step: matches its calls with the asks already made.
///
/// A request equal to an unmatched ask gets its answer, or stays pending; any other is sent as
/// a new call and recorded.
pub(crate) struct Replay<'a> {
    inner: SurfaceRouter<'a>,
    asks: &'a mut Vec<Ask>,
    /// Which asks this pass matched, one entry per ask.
    taken: Vec<bool>,
}

impl Replay<'_> {
    /// Ends the pass: forgets the answered asks it did not match, as the step now asks otherwise.
    ///
    /// A step resumes only once every ask is answered, so none forgotten is still unanswered.
    pub(crate) fn finish(self) -> Finished {
        let Self { inner, asks, taken } = self;
        let sent = inner.sent().to_vec();
        debug_assert_eq!(asks.len(), taken.len(), "one flag per ask");
        let matched = std::mem::take(asks).into_iter().zip(taken);
        asks.extend(matched.filter_map(|(ask, taken)| taken.then_some(ask)));
        Finished { sent }
    }
}

impl Router for Replay<'_> {
    fn agent_call(&mut self, request: AgentRequest, _: Mode) -> Routed {
        let known = self
            .asks
            .iter()
            .zip(&self.taken)
            .position(|(ask, taken)| !taken && ask.request == request);
        if let Some(position) = known {
            self.taken[position] = true;
            return match &self.asks[position].answer {
                Some(value) => Routed::Value(value.clone()),
                None => Routed::Pending,
            };
        }
        let routed = self.inner.agent_call(request.clone(), Mode::Imperative);
        if let (Routed::Pending, Some(id)) = (&routed, self.inner.sent().last()) {
            self.asks.push(Ask {
                request,
                id: id.clone(),
                answer: None,
            });
            self.taken.push(true);
        }
        routed
    }
}
