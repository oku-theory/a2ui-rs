//! Relaxing depths over the part of the graph a message can change, and finding its cycles.

use std::collections::{HashMap, HashSet, VecDeque};

use super::{Candidate, Fault, ROOT, tick};
use crate::surface::View;

/// How many ids of a cycle its fault lists.
const MAX_CYCLE_IDS: usize = 8;

/// The depths relaxation found for the components the seeds reach.
#[derive(Debug)]
pub(super) struct Relaxed {
    /// Each such component's longest distance from `root`, `None` when `root` does not reach it.
    pub(super) depths: Vec<(String, Option<usize>)>,
}

/// Relaxes the depths of the components `seeds` reach in `candidate`, in topological order.
///
/// A component's depth is one more than its deepest parent's, `root` being at 0; a parent
/// outside the set keeps its stored depth. Every cycle of the candidate graph runs through a
/// component of the set, so the components the order cannot place hold one (or lie below one).
///
/// # Errors
///
/// A [`Fault::Cycle`] naming the cycle a sort of the whole candidate graph would report.
pub(super) fn relax(
    candidate: &Candidate<'_>,
    view: &View<'_>,
    seeds: Vec<String>,
) -> Result<Relaxed, Fault> {
    let inside = closure(candidate, view, seeds);
    let mut waiting: HashMap<&str, usize> = HashMap::with_capacity(inside.len());
    for id in &inside {
        let count = candidate
            .parents(id)
            .filter_map(|seq| view.id_at(seq))
            .filter(|parent| {
                tick();
                inside.contains(*parent)
            })
            .count();
        waiting.insert(id, count);
    }
    let mut ready: VecDeque<&str> = waiting
        .iter()
        .filter(|&(_, &count)| count == 0)
        .map(|(&id, _)| id)
        .collect();
    let mut depths: HashMap<&str, Option<usize>> = HashMap::with_capacity(inside.len());
    while let Some(id) = ready.pop_front() {
        let mut best = (id == ROOT).then_some(0);
        for parent in candidate.parents(id).filter_map(|seq| view.id_at(seq)) {
            tick();
            let known = match depths.get(parent) {
                Some(depth) => *depth,
                None => candidate.graph.depth.get(parent).copied().flatten(),
            };
            if let Some(known) = known {
                best = best.max(Some(known + 1));
            }
        }
        depths.insert(id, best);
        for child in present_children(candidate, view, id) {
            if let Some(count) = waiting.get_mut(child) {
                *count -= 1;
                if *count == 0 {
                    ready.push_back(child);
                }
            }
        }
    }
    let stuck: HashSet<&str> = inside
        .iter()
        .map(String::as_str)
        .filter(|id| !depths.contains_key(id))
        .collect();
    let seq = |id: &str| view.seq(id).unwrap_or(u64::MAX);
    if let Some(start) = stuck.iter().copied().min_by_key(|id| seq(id)) {
        return Err(cycle(candidate, view, &stuck, start));
    }
    Ok(Relaxed {
        depths: depths
            .into_iter()
            .map(|(id, depth)| (id.to_owned(), depth))
            .collect(),
    })
}

/// The children of `id` the view holds.
fn present_children<'c, 'v, 'w>(
    candidate: &Candidate<'c>,
    view: &'v View<'w>,
    id: &str,
) -> impl Iterator<Item = &'c str> + use<'c, 'v, 'w> {
    candidate
        .children(id)
        .iter()
        .map(String::as_str)
        .filter(|child| view.seq(child).is_some())
}

/// The ids reachable from `seeds` over the edges between components the view holds.
fn closure(candidate: &Candidate<'_>, view: &View<'_>, seeds: Vec<String>) -> HashSet<String> {
    let mut inside: HashSet<String> = HashSet::new();
    let mut pending: Vec<String> = Vec::new();
    for seed in seeds {
        if inside.insert(seed.clone()) {
            pending.push(seed);
        }
    }
    while let Some(id) = pending.pop() {
        for child in present_children(candidate, view, &id) {
            tick();
            if !inside.contains(child) {
                inside.insert(child.to_owned());
                pending.push(child.to_owned());
            }
        }
    }
    inside
}

/// A cycle among the components a topological sort leaves, which all have a parent among them.
///
/// It walks parents from `start`, the earliest stuck component, until one repeats, then turns the loop
/// to run forward from its earliest component.
fn cycle<'s>(
    candidate: &Candidate<'_>,
    view: &View<'_>,
    stuck: &HashSet<&'s str>,
    start: &'s str,
) -> Fault {
    let seq = |id: &str| view.seq(id).unwrap_or(u64::MAX);
    let mut seen_at: HashMap<&str, usize> = HashMap::new();
    let mut path: Vec<&str> = Vec::new();
    let mut node = start;
    let from = loop {
        if let Some(&at) = seen_at.get(node) {
            break at;
        }
        seen_at.insert(node, path.len());
        path.push(node);
        let parent = candidate
            .parents(node)
            .filter_map(|parent| view.id_at(parent))
            .find(|parent| {
                tick();
                stuck.contains(*parent)
            });
        // Every component left has a parent left: one without would have been sorted.
        debug_assert!(parent.is_some(), "a stuck component has no stuck parent");
        match parent {
            Some(parent) => node = parent,
            None => break 0,
        }
    };
    let mut ring = path.split_off(from);
    ring.reverse();
    if let Some(first) = ring
        .iter()
        .enumerate()
        .min_by_key(|&(_, id)| seq(id))
        .map(|(at, _)| at)
    {
        ring.rotate_left(first);
    }
    Fault::Cycle {
        more: ring.len() > MAX_CYCLE_IDS,
        ids: ring
            .iter()
            .take(MAX_CYCLE_IDS)
            .map(|&id| id.to_owned())
            .collect(),
    }
}
