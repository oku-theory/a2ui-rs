//! Writing the data model: an agent's `updateDataModel` and a host's write through a node.

use serde_json::Value;

use super::nodes::Source;
use super::reactive::Pass;
use super::{MessageProcessor, Outcome, state_limit};
use crate::data::{Undo, Write};
use crate::error::{Error, ProcessFailure};
use crate::message::UpdateDataModel;
use crate::node::{NodeId, Prop, Touched};
use crate::pointer::Pointer;
use crate::surface::Surface;

impl MessageProcessor {
    /// Writes `value` through a node's bare path binding.
    ///
    /// `property` names the binding of node `node`. The write acts as the user editing the node
    /// would, and refreshes the nodes that read what it changed. The value is stored verbatim:
    /// no schema or type check applies, only the state limits.
    ///
    /// The path is the binding's own, resolved in the node's data scope when the node was
    /// resolved, so a template item writes below its own item. Every node reading the path
    /// emits, the written node included. A `null` deletes the value. The outcome drains the
    /// queued changes, and delivers what a failed batch carried, as
    /// [`MessageProcessor::handle`] does; the path joins
    /// [`ChangeSet::paths`](crate::ChangeSet::paths).
    ///
    /// # Errors
    ///
    /// An `IntegrityError` when the processor holds no surface `surface` or its tree no node
    /// `node`; a `ValidationError` when `property` is not a bare path binding of the node (a
    /// literal, a call, a formatted string, a child or an action are read-only); else the state
    /// limit a write past the data model or node limit meets, or a `ValidationError` when a node
    /// refresh meets a template that does not parse. A refused write changes nothing, a deletion
    /// included.
    pub fn write(
        &mut self,
        surface: &str,
        node: NodeId,
        property: &str,
        value: Value,
    ) -> Result<Outcome, Error> {
        let mut outcome = self
            .write_through(surface, node, property, &value)
            .map_err(|error| error.with_surface(surface))?;
        outcome.changes = self.take_changes();
        Ok(self.carried(outcome))
    }

    fn write_through(
        &mut self,
        surface: &str,
        node: NodeId,
        property: &str,
        value: &Value,
    ) -> Result<Outcome, Error> {
        if !self.surfaces.contains_key(surface) {
            return Err(ProcessFailure::SurfaceNotFound { id: surface.into() }.into());
        }
        let held = self
            .node(surface, node)
            .ok_or(ProcessFailure::NodeNotFound { id: node.get() })?;
        let Some(Prop::Binding {
            write: Some(path), ..
        }) = held.prop(property)
        else {
            return Err(ProcessFailure::NotWritable {
                property: property.into(),
            }
            .into());
        };
        let path = path.clone();
        self.apply_write(surface, &path, value)
    }

    /// Writes the message's value, then refreshes the nodes that read what it changed.
    ///
    /// A scalar or array root is refused, and a write past the node limit is undone and refused.
    pub(super) fn update_data_model(&mut self, update: &UpdateDataModel) -> Result<Outcome, Error> {
        self.apply_write(&update.surface_id, &update.path, &update.value)
    }

    /// Writes `value` at `path` of surface `id`, refreshes the nodes that read what it changed
    /// and queues the path as written, unless the write changed nothing.
    fn apply_write(&mut self, id: &str, path: &Pointer, value: &Value) -> Result<Outcome, Error> {
        let written = self.write_data(id, path, value)?;
        let changed = written.is_some();
        let outcome = self.refresh_written(id, path, written)?;
        if changed {
            self.changes.paths.push((id.to_owned(), path.clone()));
        }
        Ok(outcome)
    }

    /// Refreshes the nodes of surface `id` that read what the write `written` changed.
    ///
    /// A refresh that fails puts the data model back as it was and gives the error.
    pub(super) fn refresh_written(
        &mut self,
        id: &str,
        path: &Pointer,
        written: Option<(Option<Undo>, Write)>,
    ) -> Result<Outcome, Error> {
        let (true, Some((undo, write))) = (self.resolves(id), written) else {
            return Ok(Outcome::default());
        };
        let touched = Touched {
            components: Vec::new(),
            nodes: match (self.trees.get(id), self.surfaces.get(id)) {
                (Some(tree), Some(surface)) => tree.notified(&write, surface.data_model()),
                _ => Vec::new(),
            },
        };
        match self.prepare_nodes(Source::Stored(id), None, &touched, Pass::First) {
            Ok(prepared) => Ok(self.commit_nodes(id, prepared)),
            Err(error) => {
                self.restore(id, path, undo, &write);
                Err(error)
            }
        }
    }

    /// Puts the data model back as it was before a write the node refresh refused.
    ///
    /// A deletion has no [`Undo`]: the value it removed is set again.
    pub(super) fn restore(&mut self, id: &str, path: &Pointer, undo: Option<Undo>, write: &Write) {
        let Some(model) = self.surfaces.get_mut(id).map(Surface::data_model_mut) else {
            return;
        };
        let restored = match (undo, write.before()) {
            (Some(undo), _) => model.undo(undo),
            (None, Some(before)) => model.set(path, before.clone()).map(drop),
            (None, None) => Ok(()),
        };
        debug_assert!(restored.is_ok(), "the undo of a write failed");
    }

    /// Writes `value` at `path` of surface `surface_id`, within the data model node limit.
    ///
    /// Gives how to undo the write, which a deletion has none of, and what it changed; `None`
    /// when nothing changed.
    pub(super) fn write_data(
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
