//! The component graph a surface stores, checked and updated incrementally (Decision 127).
//!
//! `Graph` keeps, for the stored components, each one's children, each child's parents, each
//! component's depth below `root`, and the ordered offenders (references to absent components,
//! components `root` does not reach). A message changes the edges of a few components: [`Graph::stage`]
//! seeds from the edge-set diff, relaxes the depths of what those edges reach, applies the
//! topology checks (Decision 71) to that set and returns a [`GraphDelta`] without touching the
//! graph; [`Graph::commit`] applies it. Each check names the same first offender, in arrival
//! order, as one pass over the whole surface would.

mod delta;
mod relax;

use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(crate) use delta::GraphDelta;

/// The id every surface's tree starts from.
pub(crate) const ROOT: &str = "root";

#[cfg(test)]
thread_local! {
    /// How many steps this thread's graph work took: nodes, edges and entries visited.
    pub(crate) static WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts one step of graph work, for the scaling tests.
fn tick() {
    #[cfg(test)]
    WORK.with(|work| work.set(work.get() + 1));
}

/// The first fault a staged message gives the component graph, by the order of the checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fault {
    /// A component lists itself as a child.
    SelfReference { id: String },
    /// A component lists a child that no component has.
    Dangling { parent: String, child: String },
    /// A cycle, starting at its earliest component, and whether it has more than `ids`.
    Cycle { ids: Vec<String>, more: bool },
    /// There are components but no `root`.
    MissingRoot,
    /// A component `root` does not reach.
    Unreachable { id: String },
    /// A component deeper than the limit below `root`.
    TooDeep { id: String, depth: usize },
}

/// The edges, depths and offenders of a surface's stored components.
#[derive(Debug, Default)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub(crate) struct Graph {
    /// The child ids each stored component holds, in slot order, each once; one may be absent.
    /// A component with no children has no entry.
    children: HashMap<String, Vec<String>>,
    /// The stored parents of each child id (stored or not): arrival sequence to slot index.
    parents: HashMap<String, BTreeMap<u64, usize>>,
    /// Each stored component's longest distance from `root`, `None` when `root` does not reach it.
    depth: HashMap<String, Option<usize>>,
    /// The sequences of the stored components `root` does not reach.
    unreachable: BTreeSet<u64>,
    /// The `(parent sequence, slot index)` of each stored edge to an absent component.
    dangling: BTreeSet<(u64, usize)>,
}

impl Graph {
    /// Whether `root` reaches the stored component `id`.
    pub(crate) fn was_reached(&self, id: &str) -> bool {
        self.depth.get(id).copied().flatten().is_some()
    }

    /// Applies `delta`, which this graph staged and nothing has changed it since.
    pub(crate) fn commit(&mut self, delta: GraphDelta) {
        for id in &delta.removed {
            self.depth.remove(id);
        }
        for (id, children) in delta.children {
            match children {
                Some(list) if !list.is_empty() => _ = self.children.insert(id, list),
                _ => _ = self.children.remove(&id),
            }
        }
        for (id, parents) in delta.parents {
            if parents.is_empty() {
                self.parents.remove(&id);
            } else {
                self.parents.insert(id, parents);
            }
        }
        self.depth.extend(delta.depth);
        for seq in &delta.unreachable_remove {
            self.unreachable.remove(seq);
        }
        self.unreachable.extend(delta.unreachable_add);
        for entry in &delta.dangling_remove {
            self.dangling.remove(entry);
        }
        self.dangling.extend(delta.dangling_add);
    }

    /// This graph with `delta` laid over it, as `commit(delta)` would leave it.
    pub(crate) fn candidate<'g>(&'g self, delta: &'g GraphDelta) -> Candidate<'g> {
        Candidate { graph: self, delta }
    }
}

/// A graph and the delta staged for it: the graph a commit would leave, read without storing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Candidate<'g> {
    graph: &'g Graph,
    delta: &'g GraphDelta,
}

impl<'g> Candidate<'g> {
    /// The child ids `id` holds, in slot order; absent ones included.
    pub(crate) fn children(&self, id: &str) -> &'g [String] {
        match self.delta.children.get(id) {
            Some(Some(list)) => list,
            Some(None) => &[],
            None => self.graph.children.get(id).map_or(&[], Vec::as_slice),
        }
    }

    /// The arrival sequences of the components holding `id` as a child, ascending.
    pub(crate) fn parents(&self, id: &str) -> impl Iterator<Item = u64> + 'g {
        self.parent_map(id)
            .into_iter()
            .flat_map(|map| map.keys().copied())
    }

    /// The parents of `id` with the slot each holds it in.
    fn parent_map(&self, id: &str) -> Option<&'g BTreeMap<u64, usize>> {
        self.delta
            .parents
            .get(id)
            .or_else(|| self.graph.parents.get(id))
    }

    /// Whether `root` reaches the component `id` once the delta is stored.
    pub(crate) fn reached(&self, id: &str) -> bool {
        match self.delta.depth.get(id) {
            Some(depth) => depth.is_some(),
            None => !self.delta.removed.contains(id) && self.graph.was_reached(id),
        }
    }

    /// The components `root` reaches once the delta is stored but did not before.
    pub(crate) fn newly_reached(&self) -> impl Iterator<Item = &'g str> {
        let graph = self.graph;
        self.delta
            .depth
            .iter()
            .filter(move |(id, depth)| depth.is_some() && !graph.was_reached(id))
            .map(|(id, _)| id.as_str())
    }
}

#[cfg(test)]
mod oracle;
#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
