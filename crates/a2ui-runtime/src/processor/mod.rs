//! Applies agent messages to the surfaces a renderer holds.
//!
//! [`MessageProcessor::handle`] checks a message against the surfaces, catalogs and
//! [`StateLimits`], then applies it; a refused message changes nothing. The host turns an error
//! into a reply with [`RendererMessage::error`](crate::RendererMessage::error).

mod actions;
mod changes;
pub(crate) mod children;
mod components;
mod composition;
#[cfg(test)]
pub(crate) mod host_support;
mod limits;
mod nodes;
mod outcome;
mod reactive;
mod remove;
mod reports;
mod resolve;
mod rpc;
mod rules;
mod settle;
#[cfg(test)]
pub(crate) mod test_support;
mod topology;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;

use crate::action::run::ActionRun;
use crate::catalog::CatalogSet;
use crate::clock::Clock;
use crate::data::{Undo, Write};
use crate::error::{Error, ProcessFailure};
use crate::evaluate::{Evaluation, Evaluator, Scope};
use crate::function::FunctionRegistry;
use crate::message::{
    AgentMessage, CreateSurface, MessageLimits, UpdateComponents, UpdateDataModel,
};
use crate::node::{Node, NodeId, NodeIds, NodeTree, Touched};
use crate::pointer::Pointer;
use crate::rpc::PendingCalls;
use crate::surface::Surface;
use nodes::Source;

pub use changes::{ChangeSet, NodeChange};
pub use limits::StateLimits;
pub use outcome::{Outcome, Settled};
pub(crate) use reactive::ScopeSpec;
pub use reactive::{Pass, Resolved};
pub(crate) use resolve::component_catalog;
pub use rules::ValidationRules;

/// Keeps a renderer's surfaces and applies the agent's messages to them.
///
/// It owns the [`CatalogSet`] the surfaces' components are checked against and the
/// [`FunctionRegistry`] their calls run. It does no I/O: the host reads messages from its
/// transport and hands them over.
#[derive(Debug)]
pub struct MessageProcessor {
    catalogs: CatalogSet,
    functions: FunctionRegistry,
    surfaces: BTreeMap<String, Surface>,
    limits: MessageLimits,
    state_limits: StateLimits,
    rules: ValidationRules,
    clock: Arc<dyn Clock>,
    calls: PendingCalls,
    runs: Vec<rpc::Run>,
    actions: Vec<ActionRun>,
    /// Whether surfaces resolve to node trees.
    with_nodes: bool,
    trees: BTreeMap<String, NodeTree>,
    node_ids: NodeIds,
    /// What changed since the host last took the changes.
    changes: ChangeSet,
}

impl MessageProcessor {
    /// A processor with no surface, checking against `catalogs` under default limits.
    ///
    /// It reads the time from `clock`, for the deadlines of its calls to the agent.
    pub fn new(catalogs: CatalogSet, clock: Arc<dyn Clock>) -> Self {
        let state_limits = StateLimits::default();
        Self {
            catalogs,
            functions: FunctionRegistry::new(),
            surfaces: BTreeMap::new(),
            limits: MessageLimits::default(),
            calls: PendingCalls::new(state_limits.max_pending_calls()),
            state_limits,
            rules: ValidationRules::default(),
            clock,
            runs: Vec::new(),
            actions: Vec::new(),
            with_nodes: false,
            trees: BTreeMap::new(),
            node_ids: NodeIds::default(),
            changes: ChangeSet::default(),
        }
    }

    /// This processor resolving each surface into a tree of nodes, read with
    /// [`MessageProcessor::root`] and [`MessageProcessor::node`], when `on`.
    ///
    /// Off by default, and set before the first `createSurface`. The tree of a surface is built
    /// as its `createSurface` is applied, then refreshed by each `updateComponents` and
    /// `updateDataModel` that reaches it; a surface created earlier gets its tree, built from
    /// nothing, at its next such message.
    pub fn with_nodes(self, on: bool) -> Self {
        Self {
            with_nodes: on,
            ..self
        }
    }

    /// This processor reading batch messages under `limits`.
    pub fn with_limits(self, limits: MessageLimits) -> Self {
        Self { limits, ..self }
    }

    /// This processor keeping its state within `limits`.
    pub fn with_state_limits(self, limits: StateLimits) -> Self {
        Self {
            calls: self.calls.with_max_pending(limits.max_pending_calls()),
            state_limits: limits,
            ..self
        }
    }

    /// This processor ending a call to the agent after `timeout_ms` unless the call says so.
    ///
    /// By default a call waits for ever; [`MessageProcessor::expire`] ends the late ones.
    pub fn with_default_timeout_ms(self, timeout_ms: u64) -> Self {
        Self {
            calls: self.calls.with_default_timeout_ms(Some(timeout_ms)),
            ..self
        }
    }

    /// This processor naming its calls to the agent `<prefix>-<n>` instead of `a2ui-<n>`.
    ///
    /// # Errors
    ///
    /// A validation error when `prefix` is empty, over 32 characters or outside `[A-Za-z0-9_.-]`.
    pub fn with_call_id_prefix(self, prefix: &str) -> Result<Self, Error> {
        Ok(Self {
            calls: self.calls.with_prefix(prefix)?,
            ..self
        })
    }

    /// This processor sending calls to the agent when `routing`, else failing each `NO_LISTENER`.
    ///
    /// Routing is on by default; a host with no agent to send to turns it off.
    pub fn with_agent_routing(self, routing: bool) -> Self {
        Self {
            calls: self.calls.with_routing(routing),
            ..self
        }
    }

    /// This processor running calls with the implementations `functions` binds.
    pub fn with_functions(self, functions: FunctionRegistry) -> Self {
        Self { functions, ..self }
    }

    /// This processor checking components under `rules` unless a call names others.
    pub fn with_rules(self, rules: ValidationRules) -> Self {
        Self { rules, ..self }
    }

    /// Applies one message under this processor's [`ValidationRules`].
    ///
    /// A `callRendererFunction` runs without a user activation: see
    /// [`MessageProcessor::handle_with_activation`].
    ///
    /// # Errors
    ///
    /// The first check the message fails; a refused message changes nothing. An error from a
    /// message naming a surface carries its [`Error::surface_id`].
    ///
    /// The outcome drains the queued changes, those left by an earlier failed call included.
    pub fn handle(&mut self, message: &AgentMessage) -> Result<Outcome, Error> {
        self.handle_with(message, self.rules)
    }

    /// Applies one message, checking its components under `rules`.
    ///
    /// The outcome drains the queued changes, as [`MessageProcessor::handle`] does.
    ///
    /// # Errors
    ///
    /// As [`MessageProcessor::handle`].
    pub fn handle_with(
        &mut self,
        message: &AgentMessage,
        rules: ValidationRules,
    ) -> Result<Outcome, Error> {
        self.apply_draining(message, rules, false)
    }

    /// Applies one message, saying whether it arrived inside a user gesture.
    ///
    /// `user_activation` is what a `callRendererFunction` runs with. The outcome drains the
    /// queued changes, as [`MessageProcessor::handle`] does.
    ///
    /// A `callRendererFunction` is always answered: the outcome holds one
    /// `rendererFunctionResponse`, a refusal included, unless its arguments wait for the agent
    /// (then the answer comes once the calls they wait for end). An `agentFunctionResponse` ends
    /// the call it answers; one for no call in flight is ignored.
    ///
    /// # Errors
    ///
    /// As [`MessageProcessor::handle`].
    pub fn handle_with_activation(
        &mut self,
        message: &AgentMessage,
        user_activation: bool,
    ) -> Result<Outcome, Error> {
        self.apply_draining(message, self.rules, user_activation)
    }

    /// Applies one message and moves the queued changes into its outcome.
    fn apply_draining(
        &mut self,
        message: &AgentMessage,
        rules: ValidationRules,
        user_activation: bool,
    ) -> Result<Outcome, Error> {
        let mut outcome = self.apply(message, rules, user_activation)?;
        outcome.changes = self.take_changes();
        Ok(outcome)
    }

    /// Applies one message, its components checked under `rules`.
    fn apply(
        &mut self,
        message: &AgentMessage,
        rules: ValidationRules,
        user_activation: bool,
    ) -> Result<Outcome, Error> {
        match message {
            AgentMessage::CreateSurface(create) => self
                .create_surface(create, rules)
                .map_err(|error| error.with_surface(&create.surface_id)),
            AgentMessage::UpdateComponents(update) => self
                .update_components(update, rules)
                .map_err(|error| error.with_surface(&update.surface_id)),
            AgentMessage::UpdateDataModel(update) => self
                .update_data_model(update)
                .map_err(|error| error.with_surface(&update.surface_id)),
            AgentMessage::DeleteSurface(delete) => Ok(self.delete_surface(&delete.surface_id)),
            AgentMessage::CallRendererFunction(call) => {
                Ok(self.call_renderer_function(call, user_activation))
            }
            AgentMessage::AgentFunctionResponse(response) => Ok(self.settle_response(response)),
        }
    }

    /// Removes the surface and ends its calls, which the outcome settles `CANCELLED`.
    fn delete_surface(&mut self, id: &str) -> Outcome {
        if self.surfaces.remove(id).is_some() {
            self.changes.deleted_surfaces.push(id.to_owned());
        }
        self.drop_tree(id);
        let outcome = self.cancel_surface_calls(id);
        self.calls.forget_surface(id);
        outcome
    }

    /// Reads and applies a batch in order, stopping at the first error.
    ///
    /// A batch is an array of messages or an object whose only key is `messages`. Each message
    /// is read only once the previous one is applied. The outcome drains the queued changes once,
    /// at the end, those left by an earlier failed call included.
    ///
    /// # Errors
    ///
    /// A validation error when `batch` has neither shape; else the first message's error, with
    /// its [`Error::message_index`]. Earlier messages stay applied; later ones are never read.
    /// An `Err` carries no [`Outcome`]: what the earlier messages produced is dropped with it, but
    /// their changes stay queued for [`MessageProcessor::take_changes`] and the next `Ok`.
    pub fn handle_batch(&mut self, batch: &Value) -> Result<Outcome, Error> {
        self.handle_batch_with(batch, self.rules)
    }

    /// Reads and applies a batch as [`MessageProcessor::handle_batch`], under `rules`.
    ///
    /// # Errors
    ///
    /// As [`MessageProcessor::handle_batch`].
    pub fn handle_batch_with(
        &mut self,
        batch: &Value,
        rules: ValidationRules,
    ) -> Result<Outcome, Error> {
        let limits = self.limits;
        let mut outcome = Outcome::default();
        for (index, message) in AgentMessage::batch(batch, &limits)?.enumerate() {
            outcome.merge(
                self.apply(&message?, rules, false)
                    .map_err(|error| error.at_message(index))?,
            );
        }
        outcome.changes.merge(self.take_changes());
        Ok(outcome)
    }

    /// The surface whose id is `id`, if the processor holds it.
    pub fn surface(&self, id: &str) -> Option<&Surface> {
        self.surfaces.get(id)
    }

    /// The root node of surface `surface`, when this processor resolves nodes and the surface
    /// holds a `root` component.
    pub fn root(&self, surface: &str) -> Option<NodeId> {
        self.trees.get(surface)?.root()
    }

    /// The node `id` of surface `surface`, as of the last message applied.
    pub fn node(&self, surface: &str, id: NodeId) -> Option<&Node> {
        self.trees.get(surface)?.node(id)
    }

    /// The catalogs surfaces are checked against.
    pub fn catalogs(&self) -> &CatalogSet {
        &self.catalogs
    }

    /// The function implementations calls run.
    pub fn functions(&self) -> &FunctionRegistry {
        &self.functions
    }

    /// `value` evaluated in the root scope of surface `surface_id`.
    ///
    /// Calls resolve in the surface's default catalog unless they name one; `user_activation`
    /// tells whether the evaluation runs inside a user gesture.
    ///
    /// # Errors
    ///
    /// An `IntegrityError` when the processor holds no surface `surface_id`. Failed bindings are
    /// not errors here: they are in [`Evaluation::errors`].
    pub fn evaluate(
        &self,
        surface_id: &str,
        value: &Value,
        user_activation: bool,
    ) -> Result<Evaluation, Error> {
        let surface = self.surfaces.get(surface_id).ok_or_else(|| {
            Error::from(ProcessFailure::SurfaceNotFound {
                id: surface_id.into(),
            })
            .with_surface(surface_id)
        })?;
        let scope = Scope::new(surface.id(), surface.catalog_id(), surface.data_model())
            .with_user_activation(user_activation);
        Ok(Evaluator::new(&self.catalogs, &self.functions).evaluate(value, &scope))
    }

    /// Checks a `createSurface` (duplicate, surface count, catalog, components, data model size),
    /// resolves its tree when nodes are on, then inserts the surface.
    ///
    /// The outcome holds the calls and errors resolving the tree produced.
    fn create_surface(
        &mut self,
        create: &CreateSurface,
        rules: ValidationRules,
    ) -> Result<Outcome, Error> {
        let id = &create.surface_id;
        if self.surfaces.contains_key(id) {
            return Err(ProcessFailure::SurfaceExists { id: id.into() }.into());
        }
        let max_surfaces = self.state_limits.max_surfaces();
        if self.surfaces.len() >= max_surfaces {
            return Err(state_limit("Surface", max_surfaces));
        }
        if let Some(catalog) = &create.catalog_id
            && self.catalogs.get(catalog).is_none()
        {
            return Err(ProcessFailure::CatalogNotFound { id: catalog.into() }.into());
        }
        let mut surface = Surface::new(create);
        let staged = components::check(
            &surface,
            &create.components,
            rules,
            &self.catalogs,
            &self.state_limits,
        )?;
        let view = surface.view(&staged);
        let delta = topology::stage(&view, &self.catalogs, rules)?;
        composition::check(&view, &delta, &self.catalogs)?;
        surface.commit(staged, delta);
        let max_nodes = self.state_limits.max_data_model_nodes();
        if surface.data_model().weighs_more_than(max_nodes) {
            return Err(state_limit("Data model node", max_nodes));
        }
        let prepared = if self.with_nodes {
            Some(self.prepare_nodes(Source::New(&surface), None, &Touched::default())?)
        } else {
            None
        };
        let outcome =
            prepared.map_or_else(Outcome::default, |prepared| self.commit_nodes(id, prepared));
        self.changes.created_surfaces.push(id.clone());
        self.surfaces.insert(id.clone(), surface);
        Ok(outcome)
    }

    /// Checks every component of `update`, then stores them all.
    ///
    /// With nodes on, the tree is refreshed first, so a message the node limit refuses changes
    /// nothing. The outcome holds the calls and errors the refresh produced.
    fn update_components(
        &mut self,
        update: &UpdateComponents,
        rules: ValidationRules,
    ) -> Result<Outcome, Error> {
        let id = &update.surface_id;
        let surface = self
            .surfaces
            .get(id)
            .ok_or_else(|| ProcessFailure::SurfaceNotFound { id: id.into() })?;
        let staged = components::check(
            surface,
            &update.components,
            rules,
            &self.catalogs,
            &self.state_limits,
        )?;
        let view = surface.view(&staged);
        let delta = topology::stage(&view, &self.catalogs, rules)?;
        composition::check(&view, &delta, &self.catalogs)?;
        let prepared = if self.with_nodes {
            let touched = Touched {
                components: staged
                    .components
                    .iter()
                    .map(|(id, _)| id.as_str())
                    .chain(staged.removed.iter().map(String::as_str))
                    .collect(),
                nodes: Vec::new(),
            };
            Some(self.prepare_nodes(Source::Stored(id), Some(&staged), &touched)?)
        } else {
            None
        };
        if let Some(surface) = self.surfaces.get_mut(id) {
            surface.commit(staged, delta);
        }
        Ok(prepared.map_or_else(Outcome::default, |prepared| self.commit_nodes(id, prepared)))
    }

    /// Writes the message's value, then refreshes the nodes that read what it changed.
    ///
    /// A scalar or array root is refused, and a write past the node limit is undone and refused.
    fn update_data_model(&mut self, update: &UpdateDataModel) -> Result<Outcome, Error> {
        let id = &update.surface_id;
        let written = self.write_data(id, &update.path, &update.value)?;
        let mut outcome = Outcome::default();
        if let (true, Some((undo, write))) = (self.with_nodes, written) {
            let touched = Touched {
                components: Vec::new(),
                nodes: match (self.trees.get(id), self.surfaces.get(id)) {
                    (Some(tree), Some(surface)) => tree.notified(&write, surface.data_model()),
                    _ => Vec::new(),
                },
            };
            match self.prepare_nodes(Source::Stored(id), None, &touched) {
                Ok(prepared) => outcome = self.commit_nodes(id, prepared),
                Err(error) => {
                    // Only a deletion has no undo, and a deletion adds no node, so it cannot
                    // reach the node limit; templates (Plan 5 task 8) can refuse it.
                    debug_assert!(undo.is_some(), "a refused refresh after a deletion");
                    if let (Some(undo), Some(surface)) = (undo, self.surfaces.get_mut(id)) {
                        let undone = surface.data_model_mut().undo(undo);
                        debug_assert!(undone.is_ok(), "the undo of a write failed");
                    }
                    return Err(error);
                }
            }
        }
        self.changes.paths.push((id.clone(), update.path.clone()));
        Ok(outcome)
    }

    /// Writes `value` at `path` of surface `surface_id`, within the data model node limit.
    ///
    /// Gives how to undo the write, which a deletion has none of, and what it changed; `None`
    /// when nothing changed.
    fn write_data(
        &mut self,
        surface_id: &str,
        path: &Pointer,
        value: &Value,
    ) -> Result<Option<(Option<Undo>, Write)>, Error> {
        let max_nodes = self.state_limits.max_data_model_nodes();
        let model = self
            .surfaces
            .get_mut(surface_id)
            .ok_or_else(|| ProcessFailure::SurfaceNotFound {
                id: surface_id.into(),
            })?
            .data_model_mut();
        if path.is_root() && !value.is_null() && !value.is_object() {
            return Err(ProcessFailure::NonObjectRoot.into());
        }
        if value.is_null() {
            // A deletion never adds a node.
            return Ok(model.set(path, Value::Null)?.map(|write| (None, write)));
        }
        let Some((undo, write)) = model.set_undoable(path, value.clone())? else {
            return Ok(None);
        };
        if model.weighs_more_than(max_nodes) {
            model.undo(undo)?;
            return Err(state_limit("Data model node", max_nodes));
        }
        Ok(Some((Some(undo), write)))
    }
}

pub(crate) fn state_limit(what: &'static str, limit: usize) -> Error {
    ProcessFailure::StateLimit { what, limit }.into()
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mod_components_tests.rs"]
mod components_tests;

#[cfg(test)]
#[path = "mod_rollback_tests.rs"]
mod rollback_tests;
