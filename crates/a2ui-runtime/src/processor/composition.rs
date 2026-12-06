//! The `allowedParents` and `allowedChildren` checks a surface passes (Decision 73).
//!
//! They run after the topology checks, on the surface as `commit` would leave it, over the edges
//! `root` reaches that have an end in the message or whose parent `root` did not reach before
//! it (a stored orphan reattached); `root` itself has the parent `Surface`. The links come from
//! the graph's parents and children of those components: every edge of a component the message
//! sends is checked (its type may have changed), and no edge of one it does not send, unless
//! its child is the message's. A removal alone adds no edge, so it re-runs nothing. Edges come in arrival order of the child, then of the
//! parent; per edge, the child's `allowedParents` is checked before the parent's
//! `allowedChildren`. The first refusal is the error.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

use super::children::{ChildRef, component_children};
use super::resolve::component_catalog;
use crate::catalog::{CatalogSet, ComponentDef};
use crate::detail::{Detail, DetailCode};
use crate::error::{Allowed, Error, ProcessFailure};
use crate::surface::graph::ROOT;
use crate::surface::{GraphDelta, View};

/// The name and type of the parent `root` has.
const SURFACE: &str = "Surface";

/// A component's type name and its definition, `None` when its catalog lacks the type.
type Kind<'a> = (&'a str, Option<&'a ComponentDef>);

// MVP: t-1689. Composition runs only when a components message is processed; a later mutation
// that changes a reachable component's type without touching its edges must re-run it.
/// Checks the composition constraints of the edges `view` gains from its message.
///
/// A component whose catalog lacks its type (accepted by `allow_unknown_elements`) is checked
/// neither as a parent nor as a child, and a dangling reference is not checked. `delta` is what
/// the surface's graph staged for the message.
///
/// # Errors
///
/// The first `UnallowedParent` or `UnallowedChild`, at its path in the message, with one
/// detail there; both carry the surface id. An edge with neither end in the message (a
/// reattached orphan's) has no path in it: the error then has no path and no detail.
pub(crate) fn check(view: &View<'_>, delta: &GraphDelta, set: &CatalogSet) -> Result<(), Error> {
    compose(view, delta, set).map_err(|error| error.with_surface(view.surface().id()))
}

/// The edges to check, each (parent id or `Surface`, child id), by the child's and the parent's
/// arrival sequence.
type Pairs<'a> = BTreeMap<(u64, Option<u64>), (Option<&'a str>, &'a str)>;

/// One edge to check, and where each refusal of it points in the message.
struct Link<'a> {
    /// The parent's id, `None` for `Surface`.
    parent: Option<&'a str>,
    child: &'a str,
    /// Where an `UnallowedParent` points: the child, else the parent's slot.
    parent_fault: Option<String>,
    /// Where an `UnallowedChild` points: the parent's slot, else the child.
    child_fault: Option<String>,
}

/// The child slots of the components the message sends, read once each.
struct Slots<'a> {
    view: &'a View<'a>,
    set: &'a CatalogSet,
    read: HashMap<&'a str, Vec<ChildRef<'a>>>,
}

impl<'a> Slots<'a> {
    /// The path in the message to where `parent`, a component of it, holds `child`.
    fn path(&mut self, parent: &'a str, child: &str) -> Result<Option<String>, Error> {
        let Some(at) = self.view.sent_at(parent) else {
            return Ok(None);
        };
        if !self.read.contains_key(parent) {
            let Some(component) = self.view.get(parent) else {
                return Ok(None);
            };
            let refs = component_children(self.view.surface(), parent, component, self.set)?;
            self.read.insert(parent, refs);
        }
        Ok(self
            .read
            .get(parent)
            .and_then(|refs| refs.iter().find(|held| held.id == child))
            .map(|held| format!("/components/{at}{}", held.pointer())))
    }
}

fn compose(view: &View<'_>, delta: &GraphDelta, set: &CatalogSet) -> Result<(), Error> {
    if view.seq(ROOT).is_none() {
        return Ok(());
    }
    let surface = view.surface();
    let candidate = surface.graph().candidate(delta);
    let at = |id: &str| view.sent_at(id).map(|index| format!("/components/{index}"));
    let mut slots = Slots {
        view,
        set,
        read: HashMap::new(),
    };
    // The edges to check by (child, parent) in arrival order, `Surface` first.
    let mut pairs = Pairs::new();
    let mut add = |parent: &str, child: &str| {
        let (Some(parent_seq), Some(child_seq)) = (view.seq(parent), view.seq(child)) else {
            return;
        };
        if let (Some(parent), Some(child)) = (view.id_at(parent_seq), view.id_at(child_seq)) {
            pairs.insert((child_seq, Some(parent_seq)), (Some(parent), child));
        }
    };
    for (id, _) in &view.staged().components {
        let id = id.as_str();
        for parent in candidate.parents(id).filter_map(|seq| view.id_at(seq)) {
            if candidate.reached(parent) {
                add(parent, id);
            }
        }
        if candidate.reached(id) {
            for child in candidate.children(id) {
                add(id, child);
            }
        }
    }
    for parent in candidate.newly_reached() {
        for child in candidate.children(parent) {
            add(parent, child);
        }
    }
    if let (Some(seq), Some(_)) = (view.seq(ROOT), view.sent_at(ROOT)) {
        pairs.insert((seq, None), (None, ROOT));
    }
    let mut links: Vec<Link<'_>> = Vec::with_capacity(pairs.len());
    for (parent, child) in pairs.into_values() {
        let own = at(child);
        let slot = match parent {
            Some(parent) => slots.path(parent, child)?,
            None => None,
        };
        let (parent_fault, child_fault) = match parent {
            None => (own.clone(), own),
            Some(_) => (own.clone().or_else(|| slot.clone()), slot.or(own)),
        };
        links.push(Link {
            parent,
            child,
            parent_fault,
            child_fault,
        });
    }
    let kind = |id: &str| -> Result<Option<Kind<'_>>, Error> {
        let Some(component) = view.get(id) else {
            return Ok(None);
        };
        // The components stage refused any component whose `component` is not a string, and
        // stored ones passed it too: `None` only skips what that stage already refused.
        let Some(name) = component.get("component").and_then(Value::as_str) else {
            return Ok(None);
        };
        let catalog = component_catalog(component, id, surface.id(), surface.catalog_id(), set)?;
        Ok(Some((name, catalog.component(name))))
    };
    for link in &links {
        let Some((child_type, Some(child_def))) = kind(link.child)? else {
            continue;
        };
        let child = link.child;
        let (parent, parent_type, parent_def) = match link.parent {
            None => (SURFACE, SURFACE, None),
            Some(id) => match kind(id)? {
                Some((parent_type, Some(def))) => (id, parent_type, Some(def)),
                _ => continue,
            },
        };
        if let Some(allowed) = child_def.allowed_parents()
            && !allowed.iter().any(|name| name == parent_type)
        {
            let failure = ProcessFailure::UnallowedParent {
                child: child.into(),
                child_type: child_type.into(),
                parent: parent.into(),
                parent_type: parent_type.into(),
                allowed: Allowed::new(allowed),
            };
            return Err(refuse(
                failure,
                link.parent_fault.as_deref(),
                DetailCode::UnallowedParent,
            ));
        }
        if let Some(allowed) = parent_def.and_then(ComponentDef::allowed_children)
            && !allowed.iter().any(|name| name == child_type)
        {
            let failure = ProcessFailure::UnallowedChild {
                parent: parent.into(),
                parent_type: parent_type.into(),
                child: child.into(),
                child_type: child_type.into(),
                allowed: Allowed::new(allowed),
            };
            return Err(refuse(
                failure,
                link.child_fault.as_deref(),
                DetailCode::UnallowedChild,
            ));
        }
    }
    Ok(())
}

/// `failure` at `path`, with one detail there; with neither when `path` is `None`.
fn refuse(failure: ProcessFailure, path: Option<&str>, code: DetailCode) -> Error {
    let error = Error::from(failure);
    match path {
        Some(path) => error
            .with_path(path.to_owned())
            .with_detail(Detail::new(path.to_owned(), code)),
        None => error,
    }
}

#[cfg(test)]
#[path = "composition_tests.rs"]
mod tests;
