//! The whole-surface topology checks the incremental graph replaces, kept as a test oracle.
//!
//! They read a plain ordered list of components and the child ids each holds, and walk all of
//! it: the reference the seeded differential test holds [`super::Graph::stage`] to.

use std::collections::{HashMap, VecDeque};

use super::{Fault, Graph, ROOT};
use crate::limits::MAX_MESSAGE_DEPTH;
use crate::processor::ValidationRules;

/// A component in arrival order: its id and the child ids it holds, in slot order, each once.
pub(super) type Item = (String, Vec<String>);

/// The graph a from-scratch pass over `items` gives, `seq_of` being the arrival sequence of each id.
///
/// `items` must pass the checks under rules that accept orphans, dangling references and a
/// missing `root`, so that it holds no cycle.
pub(super) fn rebuild(items: &[Item], seq_of: &dyn Fn(&str) -> Option<u64>) -> Graph {
    let position: HashMap<&str, usize> = items
        .iter()
        .enumerate()
        .map(|(at, (id, _))| (id.as_str(), at))
        .collect();
    let seq = |at: usize| seq_of(&items[at].0).expect("a stored component has a sequence");
    let mut graph = Graph::default();
    let mut children = vec![Vec::new(); items.len()];
    let mut parents = vec![Vec::new(); items.len()];
    for (at, (id, list)) in items.iter().enumerate() {
        if !list.is_empty() {
            graph.children.insert(id.clone(), list.clone());
        }
        for (slot, child) in list.iter().enumerate() {
            graph
                .parents
                .entry(child.clone())
                .or_default()
                .insert(seq(at), slot);
            match position.get(child.as_str()) {
                Some(&to) => {
                    children[at].push(to);
                    parents[to].push(at);
                }
                None => _ = graph.dangling.insert((seq(at), slot)),
            }
        }
    }
    let root = position.get(ROOT).copied();
    let depths = sort(&children, &parents, root).expect("the model holds no cycle");
    for (at, depth) in depths.into_iter().enumerate() {
        graph.depth.insert(items[at].0.clone(), depth);
        if depth.is_none() {
            graph.unreachable.insert(seq(at));
        }
    }
    graph
}

/// How many ids of a cycle its fault lists.
const MAX_CYCLE_IDS: usize = 8;

/// Checks `items` under `rules`, naming the first offender of each check in arrival order.
pub(super) fn check(items: &[Item], rules: ValidationRules) -> Result<(), Fault> {
    let id = |at: usize| items[at].0.as_str();
    let position: HashMap<&str, usize> = items
        .iter()
        .enumerate()
        .map(|(at, (id, _))| (id.as_str(), at))
        .collect();
    let edges: Vec<(usize, &str)> = items
        .iter()
        .enumerate()
        .flat_map(|(at, (_, children))| children.iter().map(move |child| (at, child.as_str())))
        .collect();
    if let Some(&(at, _)) = edges.iter().find(|&&(at, child)| id(at) == child) {
        return Err(Fault::SelfReference {
            id: id(at).to_owned(),
        });
    }
    if !rules.allows_dangling_references()
        && let Some(&(at, child)) = edges
            .iter()
            .find(|(_, child)| !position.contains_key(child))
    {
        return Err(Fault::Dangling {
            parent: id(at).to_owned(),
            child: child.to_owned(),
        });
    }
    let mut children = vec![Vec::new(); items.len()];
    let mut parents = vec![Vec::new(); items.len()];
    for &(at, child) in &edges {
        if let Some(&to) = position.get(child) {
            children[at].push(to);
            parents[to].push(at);
        }
    }
    let root = position.get(ROOT).copied();
    let depths = sort(&children, &parents, root).map_err(|cycle| Fault::Cycle {
        more: cycle.len() > MAX_CYCLE_IDS,
        ids: cycle
            .iter()
            .take(MAX_CYCLE_IDS)
            .map(|&at| id(at).to_owned())
            .collect(),
    })?;
    if root.is_none() {
        return if items.is_empty() || rules.allows_missing_root() {
            Ok(())
        } else {
            Err(Fault::MissingRoot)
        };
    }
    if !rules.allows_orphan_components()
        && let Some(at) = depths.iter().position(Option::is_none)
    {
        return Err(Fault::Unreachable {
            id: id(at).to_owned(),
        });
    }
    let too_deep = depths.iter().enumerate().find_map(|(at, depth)| {
        depth
            .filter(|&depth| depth > MAX_MESSAGE_DEPTH)
            .map(|depth| (at, depth))
    });
    match too_deep {
        Some((at, depth)) => Err(Fault::TooDeep {
            id: id(at).to_owned(),
            depth,
        }),
        None => Ok(()),
    }
}

/// Each node's longest distance from `root`, `None` when `root` does not reach it.
///
/// `Err` holds a cycle, starting at its earliest node.
fn sort(
    children: &[Vec<usize>],
    parents: &[Vec<usize>],
    root: Option<usize>,
) -> Result<Vec<Option<usize>>, Vec<usize>> {
    let mut indegree: Vec<usize> = parents.iter().map(Vec::len).collect();
    let mut depths = vec![None; children.len()];
    if let Some(root) = root {
        depths[root] = Some(0);
    }
    let mut ready: VecDeque<usize> = (0..children.len())
        .filter(|&at| indegree[at] == 0)
        .collect();
    while let Some(node) = ready.pop_front() {
        for &next in &children[node] {
            if let Some(depth) = depths[node] {
                let below = depth + 1;
                depths[next] = Some(depths[next].map_or(below, |known: usize| known.max(below)));
            }
            indegree[next] -= 1;
            if indegree[next] == 0 {
                ready.push_back(next);
            }
        }
    }
    match indegree.iter().position(|&count| count > 0) {
        None => Ok(depths),
        Some(start) => Err(cycle(parents, &indegree, start)),
    }
}

/// A cycle among the nodes the sort left, turned to run forward from its earliest node.
fn cycle(parents: &[Vec<usize>], indegree: &[usize], start: usize) -> Vec<usize> {
    let mut seen_at = vec![None; parents.len()];
    let mut path = Vec::new();
    let mut node = start;
    let from = loop {
        if let Some(at) = seen_at[node] {
            break at;
        }
        seen_at[node] = Some(path.len());
        path.push(node);
        match parents[node]
            .iter()
            .copied()
            .find(|&parent| indegree[parent] > 0)
        {
            Some(parent) => node = parent,
            None => break 0,
        }
    };
    let mut cycle = path.split_off(from);
    cycle.reverse();
    if let Some(first) = cycle
        .iter()
        .enumerate()
        .min_by_key(|&(_, &node)| node)
        .map(|(at, _)| at)
    {
        cycle.rotate_left(first);
    }
    cycle
}
