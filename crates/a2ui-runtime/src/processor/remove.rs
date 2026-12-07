//! Removing one component from a stored surface.

use super::{MessageProcessor, Outcome, Pass, composition, nodes::Source, topology};
use crate::error::{Error, ProcessFailure};
use crate::node::Touched;
use crate::surface::Staged;

impl MessageProcessor {
    /// Removes component `id` from surface `surface`, as a model-level mutation the agent
    /// protocol has no message for.
    ///
    /// The surface must stay valid under this processor's
    /// [`ValidationRules`](crate::ValidationRules) (Decisions 71-73): strict rules refuse a
    /// removal that leaves a dangling reference or, with other components remaining, no `root`
    /// (removing the last component is accepted), and relaxed rules accept it. A removal adds no
    /// edge, so the composition check has nothing to refuse today. A parent that listed the
    /// component keeps a placeholder node for it; removing `root` leaves no root node. The
    /// outcome drains the queued changes and delivers what a failed batch carried, as
    /// [`MessageProcessor::handle`] does.
    ///
    /// # Errors
    ///
    /// An `IntegrityError` when the processor holds no surface `surface` or the surface holds no
    /// component `id`; else the first topology or composition check the removal fails. A refused
    /// removal changes nothing.
    pub fn remove_component(&mut self, surface: &str, id: &str) -> Result<Outcome, Error> {
        let mut outcome = self
            .remove(surface, id)
            .map_err(|error| error.with_surface(surface))?;
        outcome.changes = self.take_changes();
        Ok(self.carried(outcome))
    }

    fn remove(&mut self, surface_id: &str, id: &str) -> Result<Outcome, Error> {
        let rules = self.rules;
        let surface =
            self.surfaces
                .get(surface_id)
                .ok_or_else(|| ProcessFailure::SurfaceNotFound {
                    id: surface_id.into(),
                })?;
        if surface.component(id).is_none() {
            return Err(ProcessFailure::ComponentNotFound { id: id.into() }.into());
        }
        let staged = Staged {
            components: Vec::new(),
            removed: vec![id.to_owned()],
        };
        let view = surface.view(&staged);
        let delta = topology::stage(&view, &self.catalogs, rules)?;
        composition::check(&view, &delta, &self.catalogs)?;
        let prepared = if self.resolves(surface_id) {
            let touched = Touched {
                components: vec![id],
                nodes: Vec::new(),
            };
            Some(self.prepare_nodes(
                Source::Stored(surface_id),
                Some(&staged),
                &touched,
                Pass::First,
            )?)
        } else {
            None
        };
        if let Some(surface) = self.surfaces.get_mut(surface_id) {
            surface.commit(staged, delta);
        }
        Ok(prepared.map_or_else(Outcome::default, |prepared| {
            self.commit_nodes(surface_id, prepared)
        }))
    }
}
