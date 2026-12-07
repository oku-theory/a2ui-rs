//! The component graph checks a surface passes before it stores components (Decision 71).
//!
//! They run on the surface as `commit` would leave it, in this order, each reporting its first
//! offender in arrival order: self-reference, dangling reference, cycle, missing root,
//! unreachable component, depth past `MAX_MESSAGE_DEPTH`. The surface's graph does the work
//! incrementally, over what the message changes; this module reads the components' edges
//! through their catalogs and words the faults.

use super::ValidationRules;
use super::children::{ChildRef, component_children};
use crate::catalog::CatalogSet;
use crate::error::{Error, ProcessFailure};
use crate::quoted::Quoted;
use crate::surface::graph::Fault;
use crate::surface::{GraphDelta, View};

/// Stages the message `view` applies against its surface's graph under `rules`.
///
/// `rules` may accept dangling references (their edges are then ignored), orphans and a
/// missing root (which skips the reachability and depth checks); never self-references, cycles
/// or depth.
///
/// # Errors
///
/// The first failed check, carrying the surface id and no path.
pub(crate) fn stage(
    view: &View<'_>,
    set: &CatalogSet,
    rules: ValidationRules,
) -> Result<GraphDelta, Error> {
    let surface = view.surface();
    let held = view
        .staged()
        .components
        .iter()
        .map(|(id, component)| component_children(surface, id, component, set))
        .collect::<Result<Vec<_>, Error>>()
        .map_err(|error| error.with_surface(surface.id()))?;
    let edges: Vec<(&str, Vec<&str>)> = view
        .staged()
        .components
        .iter()
        .zip(&held)
        .map(|((id, _), children)| (id.as_str(), children.iter().map(|c| c.id).collect()))
        .collect();
    surface
        .graph()
        .stage(view, &edges, rules)
        .map_err(|fault| fault_error(fault, view, set, &held).unwrap_or_else(|error| error))
        .map_err(|error| error.with_surface(surface.id()))
}

/// The error a graph fault is, with the field a dangling reference sits in.
///
/// # Errors
///
/// The error of a stored parent whose catalog does not resolve, which replaces the fault.
fn fault_error(
    fault: Fault,
    view: &View<'_>,
    set: &CatalogSet,
    held: &[Vec<ChildRef<'_>>],
) -> Result<Error, Error> {
    Ok(match fault {
        Fault::SelfReference { id } => ProcessFailure::SelfReference { id: id.into() }.into(),
        Fault::Dangling { parent, child } => {
            let field = field_of(view, set, held, &parent, &child)?;
            ProcessFailure::DanglingReference {
                parent: parent.into(),
                child: child.into(),
                field: Quoted::new(&field),
            }
            .into()
        }
        Fault::Cycle { ids, more } => ProcessFailure::CircularReference {
            ids: ids.into_iter().map(Into::into).collect(),
            more,
        }
        .into(),
        Fault::MissingRoot => ProcessFailure::MissingRoot.into(),
        Fault::Unreachable { id } => ProcessFailure::Unreachable { id: id.into() }.into(),
        Fault::TooDeep { id, depth } => ProcessFailure::ComponentDepth {
            id: id.into(),
            depth,
        }
        .into(),
    })
}

/// Where `parent` holds `child`, such as `children[1]`.
///
/// The parent is a component of the message (its edges are in `held`), else a stored one.
fn field_of(
    view: &View<'_>,
    set: &CatalogSet,
    held: &[Vec<ChildRef<'_>>],
    parent: &str,
    child: &str,
) -> Result<String, Error> {
    let find = |refs: &[ChildRef<'_>]| refs.iter().find(|c| c.id == child).map(ChildRef::field);
    let sent = view.sent_at(parent).and_then(|at| held.get(at));
    let field = match (sent, view.get(parent)) {
        (Some(refs), _) => find(refs),
        (None, Some(component)) => {
            find(&component_children(view.surface(), parent, component, set)?)
        }
        (None, None) => None,
    };
    // The graph holds an edge from `parent` to `child`, which its component lists.
    debug_assert!(field.is_some(), "no slot of {parent} holds {child}");
    Ok(field.unwrap_or_default())
}

#[cfg(test)]
#[path = "topology_tests.rs"]
mod tests;
