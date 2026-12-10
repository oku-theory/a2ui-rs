//! Firing a node's action: the host's side of a user gesture on a rendered node.

use serde_json::Value;

use super::{MessageProcessor, Outcome};
use crate::action::{ActionScope, Gesture};
use crate::error::{Error, ProcessFailure};
use crate::node::{NodeId, Prop};

impl MessageProcessor {
    /// Fires the action held by property `property` of node `node`, as a user gesture.
    ///
    /// This is [`MessageProcessor::invoke_with`] with a user activation.
    ///
    /// # Errors
    ///
    /// As [`MessageProcessor::invoke_with`].
    pub fn invoke(
        &mut self,
        surface: &str,
        node: NodeId,
        property: &str,
        options: Option<Value>,
    ) -> Result<Outcome, Error> {
        self.invoke_with(surface, node, property, options, true)
    }

    /// Fires the action held by property `property` of node `node`, with or without a user
    /// activation.
    ///
    /// `user_activation` is whether a user gesture, such as a click, fired it: a function that
    /// requires one fails with an execution error when it is `false`, as a programmatic call
    /// would.
    ///
    /// The action runs as [`MessageProcessor::dispatch_action`] runs it, for the node's
    /// component, in the scope the node was resolved in: its data path as the base, and the
    /// position of its template item as the index `@index` reads. `options` is the renderer's
    /// metadata envelope, `{"extensions": {...}}`; its extensions are reported as the action's
    /// `metadata.extensions`. `None`, an envelope without extensions and empty extensions
    /// report no metadata.
    ///
    /// Unlike `dispatch_action`, a call that succeeds drains the queued changes into
    /// `Outcome::changes`, the node updates the action's writes caused among them. Changes an
    /// earlier call left queued are drained too. An `Err` leaves the queue as it was.
    ///
    /// # Errors
    ///
    /// An `IntegrityError` when the processor holds no surface `surface` or its tree no node
    /// `node`; a `ValidationError` when `property` does not hold an action, when `options` is
    /// not an object or its `extensions` are not, or else as
    /// [`MessageProcessor::dispatch_action`]. Nothing is sent then.
    pub fn invoke_with(
        &mut self,
        surface: &str,
        node: NodeId,
        property: &str,
        options: Option<Value>,
        user_activation: bool,
    ) -> Result<Outcome, Error> {
        if !self.surfaces.contains_key(surface) {
            return Err(
                Error::from(ProcessFailure::SurfaceNotFound { id: surface.into() })
                    .with_surface(surface),
            );
        }
        let held = self.node(surface, node).ok_or_else(|| {
            Error::from(ProcessFailure::NodeNotFound { id: node.get() }).with_surface(surface)
        })?;
        let Some(Prop::Action(action)) = held.prop(property) else {
            return Err(Error::from(ProcessFailure::NotAnAction {
                property: property.into(),
            })
            .with_surface(surface));
        };
        let action = action.clone();
        let component = held.component_id.clone();
        let scope = ActionScope::new(held.data_path.clone(), held.items.last().copied());
        let mut gesture = if user_activation {
            Gesture::user()
        } else {
            Gesture::default()
        };
        if let Some(extensions) =
            extensions(options).map_err(|error| error.with_surface(surface))?
        {
            gesture = gesture.with_extensions(extensions);
        }
        let mut outcome = self.dispatch_action(surface, &component, &action, scope, gesture)?;
        outcome.changes.merge(self.take_changes());
        Ok(outcome)
    }
}

/// The `extensions` of the metadata envelope `options`, when it has any.
fn extensions(options: Option<Value>) -> Result<Option<serde_json::Map<String, Value>>, Error> {
    let invalid = |reason: &str| {
        Error::from(ProcessFailure::InvalidAction {
            reason: reason.into(),
        })
    };
    let Some(options) = options else {
        return Ok(None);
    };
    let Value::Object(mut envelope) = options else {
        return Err(invalid("the dispatch metadata is not an object"));
    };
    match envelope.remove("extensions") {
        None => Ok(None),
        Some(Value::Object(extensions)) => Ok((!extensions.is_empty()).then_some(extensions)),
        Some(_) => Err(invalid("the metadata extensions are not an object")),
    }
}
