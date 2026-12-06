//! Input framing, oracles and the basic catalog shared by the fuzz targets.
//!
//! A target reads its input as UTF-8 fields split at NUL bytes: JSON text never holds a raw NUL
//! (a string escapes it), so a seed of whole JSON documents and ids keeps each part whole. Small
//! parts come first and a catalog last, so libFuzzer's mutations, spread over the bytes, reach
//! them; scripts/fuzz_targets.py writes seeds in this shape. [`outcome`] makes results
//! comparable, for determinism oracles.

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use a2ui_runtime::{
    Catalog, CatalogSet, Category, Error, ErrorCode, FixedClock, MessageProcessor, Node, NodeId,
    NodeState, Prop, ValidationRules,
};

/// Splits `data` at NUL bytes into UTF-8 fields, at least one.
///
/// `None` when a field is not UTF-8. An input without NUL is one field, so `fields[0]` exists.
pub fn fields(data: &[u8]) -> Option<Vec<&str>> {
    data.split(|&byte| byte == 0)
        .map(|field| std::str::from_utf8(field).ok())
        .collect()
}

/// A result as a value: the value, or the error's code, category and message.
///
/// The runtime keeps its results free of randomness, so one input must give one outcome.
pub fn outcome<T>(result: Result<T, Error>) -> Result<T, (ErrorCode, Category, String)> {
    result.map_err(|error| (error.code(), error.category(), error.to_string()))
}

/// The shared basic catalog; its failing to load is a finding.
pub fn basic() -> &'static Catalog {
    #[expect(
        clippy::expect_used,
        reason = "the embedded catalog always loads (its tests guard it): a failure is a finding"
    )]
    a2ui_catalog_basic::catalog().expect("the basic catalog loads")
}

/// The basic catalog's JSON, serialised once: a catalog is not `Clone`, so each set reloads it.
fn basic_json() -> &'static str {
    static JSON: OnceLock<String> = OnceLock::new();
    JSON.get_or_init(|| basic().to_json().to_string())
}

/// A catalog set holding the basic catalog, reloaded from its JSON.
pub fn catalogs() -> CatalogSet {
    #[expect(
        clippy::expect_used,
        reason = "the basic catalog reloads from its own JSON (its tests guard it): a failure is a finding"
    )]
    let owned = Catalog::parse(basic_json(), None, None)
        .expect("the basic catalog does not reload from its own JSON");
    let mut set = CatalogSet::new();
    #[expect(
        clippy::expect_used,
        reason = "a set holding no other catalog takes the basic one"
    )]
    set.insert(owned)
        .expect("an empty set takes the basic catalog");
    set
}

/// A processor that resolves nodes over the basic catalog, under `rules`, routing agent calls
/// (none is ever answered, so a call stays pending).
pub fn node_processor(rules: ValidationRules) -> MessageProcessor {
    MessageProcessor::new(catalogs(), Arc::new(FixedClock::new(0)))
        .with_nodes(true)
        .with_agent_routing(true)
        .with_rules(rules)
}

/// The nodes of `surface`, from its root in depth-first order, or the first way the tree is not
/// what the surface says (see [`check_tree`]). A surface the processor lacks has no nodes.
///
/// The oracle walks from the root only: a node held and unreachable (a leak) is not seen.
pub fn node_tree(processor: &MessageProcessor, surface: &str) -> Result<Vec<Node>, String> {
    let Some(held) = processor.surface(surface) else {
        return Ok(Vec::new());
    };
    check_tree(
        processor.root(surface),
        |id| processor.node(surface, id),
        |component| held.component(component).is_some(),
    )
}

/// Walks a tree given as a root and two lookups: the node of an id, and whether the surface
/// holds a component.
///
/// A fault is one of: a child id the tree does not hold, a node reached twice (the tree is a
/// tree), a `Resolved` node whose component the surface lacks, a `Pending` node whose component
/// it holds, or a `root` component without a root node.
pub fn check_tree<'a>(
    root: Option<NodeId>,
    node: impl Fn(NodeId) -> Option<&'a Node>,
    held: impl Fn(&str) -> bool,
) -> Result<Vec<Node>, String> {
    let Some(root) = root else {
        return if held("root") {
            Err("the surface holds a root component and the tree has no root node".to_owned())
        } else {
            Ok(Vec::new())
        };
    };
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            return Err(format!("node {id:?} is reached twice"));
        }
        let Some(node) = node(id) else {
            return Err(format!("node {id:?} is listed and not held"));
        };
        let held_component = held(&node.component_id);
        match node.state {
            NodeState::Resolved if !held_component => {
                return Err(format!("`{}` is resolved but not held", node.component_id));
            }
            NodeState::Pending if held_component => {
                return Err(format!("`{}` is pending but held", node.component_id));
            }
            _ => {}
        }
        let mut children = Vec::new();
        for (_, prop) in &node.props {
            collect(prop, &mut children);
        }
        stack.extend(children.into_iter().rev());
        found.push(node.clone());
    }
    Ok(found)
}

/// Adds the nodes `prop` holds, in order, to `out`.
fn collect(prop: &Prop, out: &mut Vec<NodeId>) {
    match prop {
        Prop::Node(node) => out.push(*node),
        Prop::Nodes(nodes) => out.extend(nodes),
        Prop::List(items) => items.iter().for_each(|item| collect(item, out)),
        Prop::Object(fields) => fields.iter().for_each(|(_, field)| collect(field, out)),
        _ => {}
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
