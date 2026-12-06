//! Staging a message against the graph: the edge diff and the checks over it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::relax::{self, Relaxed};
use super::{Candidate, Fault, Graph, ROOT, tick};
use crate::limits::MAX_MESSAGE_DEPTH;
use crate::processor::ValidationRules;
use crate::surface::View;

/// What a staged message changes in a [`Graph`], computed without changing it.
#[derive(Debug, Default)]
pub(crate) struct GraphDelta {
    /// The new child list of each component the message sends, `None` for one it removes.
    pub(super) children: HashMap<String, Option<Vec<String>>>,
    /// The new parents of each child id one of those edge lists names or named.
    pub(super) parents: HashMap<String, BTreeMap<u64, usize>>,
    /// The new depth of each component the edges can change the depth of.
    pub(super) depth: HashMap<String, Option<usize>>,
    /// The ids the message removes.
    pub(super) removed: HashSet<String>,
    /// Sequences to take out of the unreachable set; applied before `unreachable_add`.
    pub(super) unreachable_remove: BTreeSet<u64>,
    /// Sequences to put in the unreachable set. An entry may be in both sets: it is removed,
    /// then added, so the order of the two steps in `commit` is load-bearing.
    pub(super) unreachable_add: BTreeSet<u64>,
    /// Edges to take out of the dangling set; applied before `dangling_add`.
    pub(super) dangling_remove: BTreeSet<(u64, usize)>,
    /// Edges to put in the dangling set. As above, remove-then-add is load-bearing.
    pub(super) dangling_add: BTreeSet<(u64, usize)>,
}

/// One component the message changes the edges of.
struct Changed<'a> {
    id: &'a str,
    seq: u64,
    /// The children it holds once the message is stored; none for a removed component.
    new: &'a [&'a str],
}

impl Graph {
    /// Stages the message `view` applies, whose components hold the children `edges` lists.
    ///
    /// `edges` has an entry for each component the message sends, in message order: its id and
    /// the child ids it holds, in slot order, each once. The graph is not changed; the delta
    /// describes what [`Graph::commit`] would do.
    ///
    /// # Errors
    ///
    /// The first fault of the checks, in this order: a self-reference, a dangling reference
    /// (unless `rules` accept them), a cycle, a missing `root` (unless accepted), an unreachable
    /// component (unless accepted), a component too deep below `root`.
    pub(crate) fn stage(
        &self,
        view: &View<'_>,
        edges: &[(&str, Vec<&str>)],
        rules: ValidationRules,
    ) -> Result<GraphDelta, Fault> {
        debug_assert_eq!(
            edges.len(),
            view.sent_seqs().len(),
            "one edge list per component"
        );
        let mut delta = GraphDelta::default();
        let mut changed: Vec<Changed<'_>> = Vec::with_capacity(edges.len());
        for ((id, children), &seq) in edges.iter().zip(view.sent_seqs()) {
            changed.push(Changed {
                id,
                seq,
                new: children,
            });
        }
        let removed_stored: Vec<(&str, u64)> = view
            .removed()
            .iter()
            .filter_map(|&id| Some((id, view.stored_seq(id)?)))
            .collect();
        delta.removed = view.removed().iter().map(|&id| id.to_owned()).collect();
        let seeds = self.diff_edges(view, &changed, &removed_stored, &mut delta);
        self.diff_dangling(view, &changed, &removed_stored, &mut delta);
        if let Some(fault) = self_reference(&changed) {
            return Err(fault);
        }
        if !rules.allows_dangling_references()
            && let Some(fault) = self.first_dangling(view, &delta)
        {
            return Err(fault);
        }
        let candidate = self.candidate(&delta);
        let relaxed = relax::relax(&candidate, view, seeds)?;
        self.apply_depths(view, relaxed, &mut delta);
        let candidate = self.candidate(&delta);
        let has_root = view.seq(ROOT).is_some();
        if !has_root {
            return if view.len() == 0 || rules.allows_missing_root() {
                Ok(delta)
            } else {
                Err(Fault::MissingRoot)
            };
        }
        if !rules.allows_orphan_components()
            && let Some(id) = self.first_unreachable(view, &candidate)
        {
            return Err(Fault::Unreachable { id });
        }
        if let Some((id, depth)) = too_deep(view, &candidate) {
            return Err(Fault::TooDeep { id, depth });
        }
        Ok(delta)
    }

    /// Fills the child lists and parent maps of `delta`, and returns the ids to relax from.
    ///
    /// The seeds are the components the message adds and the targets of the edges it adds or
    /// removes that the surface holds.
    fn diff_edges(
        &self,
        view: &View<'_>,
        changed: &[Changed<'_>],
        removed: &[(&str, u64)],
        delta: &mut GraphDelta,
    ) -> Vec<String> {
        let mut seeds: BTreeSet<String> = view.fresh().iter().map(|id| (*id).to_owned()).collect();
        // A target's parent map is copied once per message, and each entry copied is a step.
        let touch = |delta: &mut GraphDelta, target: &str| {
            tick();
            delta.parents.entry(target.to_owned()).or_insert_with(|| {
                let stored = self.parents.get(target).cloned().unwrap_or_default();
                (0..stored.len()).for_each(|_| tick());
                stored
            });
        };
        let both = changed
            .iter()
            .map(|c| (c.id, c.seq, Some(c.new)))
            .chain(removed.iter().map(|&(id, seq)| (id, seq, None)));
        for (id, seq, new) in both {
            let old = self.children.get(id).map_or(&[][..], Vec::as_slice);
            let new_ids = new.unwrap_or(&[]);
            let old_set: HashSet<&str> = old.iter().map(String::as_str).collect();
            let new_set: HashSet<&str> = new_ids.iter().copied().collect();
            for target in old
                .iter()
                .map(String::as_str)
                .chain(new_ids.iter().copied())
            {
                touch(delta, target);
                if let Some(parents) = delta.parents.get_mut(target) {
                    parents.remove(&seq);
                }
                if old_set.contains(target) != new_set.contains(target)
                    && view.seq(target).is_some()
                {
                    seeds.insert(target.to_owned());
                }
            }
            for (slot, target) in new_ids.iter().enumerate() {
                if let Some(parents) = delta.parents.get_mut(*target) {
                    parents.insert(seq, slot);
                }
            }
            delta.children.insert(
                id.to_owned(),
                new.map(|ids| ids.iter().map(|id| (*id).to_owned()).collect()),
            );
        }
        seeds.into_iter().collect()
    }

    /// Fills the dangling and unreachable bookkeeping the edge changes imply.
    fn diff_dangling(
        &self,
        view: &View<'_>,
        changed: &[Changed<'_>],
        removed: &[(&str, u64)],
        delta: &mut GraphDelta,
    ) {
        for &(_, seq) in removed {
            delta.unreachable_remove.insert(seq);
        }
        for c in changed {
            self.forget_dangling(c.seq, delta);
            for (slot, target) in c.new.iter().enumerate() {
                tick();
                if view.seq(target).is_none() {
                    delta.dangling_add.insert((c.seq, slot));
                }
            }
        }
        for &(_, seq) in removed {
            self.forget_dangling(seq, delta);
        }
        let present_changed = view
            .fresh()
            .iter()
            .map(|id| (*id, true))
            .chain(view.removed().iter().map(|&id| (id, false)));
        for (id, present) in present_changed {
            let Some(parents) = delta.parents.get(id).or_else(|| self.parents.get(id)) else {
                continue;
            };
            for (&parent, &slot) in parents {
                tick();
                if present {
                    delta.dangling_remove.insert((parent, slot));
                } else {
                    delta.dangling_add.insert((parent, slot));
                }
            }
        }
    }

    /// Marks every stored dangling edge of the component at `seq` for removal.
    fn forget_dangling(&self, seq: u64, delta: &mut GraphDelta) {
        for &entry in self.dangling.range((seq, 0)..=(seq, usize::MAX)) {
            tick();
            delta.dangling_remove.insert(entry);
        }
    }

    /// The first edge, in arrival order, to a component the message leaves absent.
    fn first_dangling(&self, view: &View<'_>, delta: &GraphDelta) -> Option<Fault> {
        let stored = self.dangling.iter().find(|entry| {
            tick();
            !delta.dangling_remove.contains(entry)
        });
        let added = delta.dangling_add.first();
        let (parent, slot) = match (stored, added) {
            (Some(a), Some(b)) => *a.min(b),
            (Some(a), None) => *a,
            (None, Some(b)) => *b,
            (None, None) => return None,
        };
        let found = view.id_at(parent).and_then(|id| {
            let child = self.candidate(delta).children(id).get(slot)?;
            Some((id, child))
        });
        // A dangling entry always names a component of the view and a slot it holds; if the
        // bookkeeping ever broke that, refuse rather than accept the reference.
        debug_assert!(found.is_some(), "a dangling entry names no edge");
        let (parent, child) = found.map_or(("", ""), |(id, child)| (id, child.as_str()));
        Some(Fault::Dangling {
            parent: parent.to_owned(),
            child: child.to_owned(),
        })
    }

    /// Stores the depths `relaxed` found in `delta`, with the unreachable set they imply.
    fn apply_depths(&self, view: &View<'_>, relaxed: Relaxed, delta: &mut GraphDelta) {
        for (id, depth) in relaxed.depths {
            if let Some(seq) = view.stored_seq(&id) {
                delta.unreachable_remove.insert(seq);
            }
            if depth.is_none()
                && let Some(seq) = view.seq(&id)
            {
                delta.unreachable_add.insert(seq);
            }
            delta.depth.insert(id, depth);
        }
    }

    /// The first component, in arrival order, that `root` does not reach.
    fn first_unreachable(&self, view: &View<'_>, candidate: &Candidate<'_>) -> Option<String> {
        let delta = candidate.delta;
        let stored = self.unreachable.iter().find_map(|&seq| {
            tick();
            let id = view.id_at(seq)?;
            (!delta.depth.contains_key(id)).then_some((seq, id))
        });
        let added = delta
            .unreachable_add
            .first()
            .and_then(|&seq| Some((seq, view.id_at(seq)?)));
        let first = match (stored, added) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        first.map(|(_, id)| id.to_owned())
    }
}

/// The first component, in arrival order, that lists itself.
fn self_reference(changed: &[Changed<'_>]) -> Option<Fault> {
    changed
        .iter()
        .filter(|c| c.new.contains(&c.id))
        .min_by_key(|c| c.seq)
        .map(|c| Fault::SelfReference {
            id: c.id.to_owned(),
        })
}

/// The first component, in arrival order, deeper than the limit below `root`.
fn too_deep(view: &View<'_>, candidate: &Candidate<'_>) -> Option<(String, usize)> {
    candidate
        .delta
        .depth
        .iter()
        .filter_map(|(id, depth)| {
            let depth = depth.filter(|&depth| depth > MAX_MESSAGE_DEPTH)?;
            Some((view.seq(id)?, id, depth))
        })
        .min_by_key(|&(seq, _, _)| seq)
        .map(|(_, id, depth)| (id.clone(), depth))
}
