//! One step of a `resolve_nodes` case: an operation, and what it must have changed.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use a2ui_runtime::{MessageProcessor, NodeChange, NodeId, Outcome, Pointer};
use serde_json::{Map, Value, json};

use super::SURFACE;
use super::dispatch::{self, Opened};
use super::positions::Positions;
use crate::compare::json_eq;
use crate::handlers::snapshot;
use crate::keys::assert_known_keys;

const EXPECT_KEYS: [&str; 11] = [
    "nodes",
    "emissions",
    "created_emissions",
    "metadata_emissions",
    "same_nodes",
    "replaced_nodes",
    "destroyed",
    "data",
    "errors",
    "events",
    "functions",
];

const NODE_KEYS: [&str; 10] = [
    "component_id",
    "type",
    "state",
    "data_path",
    "props",
    "metadata",
    "isValid",
    "validationErrors",
    "validationResults",
    "validationResult",
];

/// What the harness has seen of the tree: where every node stands now and stood last.
#[derive(Debug)]
pub struct Observed {
    /// The mounted positions now.
    pub positions: Positions,
    /// The last address each node was seen at, retired nodes included.
    seen: HashMap<NodeId, String>,
}

impl Observed {
    /// What `processor` holds of `surface` now.
    pub fn new(processor: &MessageProcessor, surface: &str) -> Result<Self, String> {
        let mut observed = Self {
            positions: Positions::default(),
            seen: HashMap::new(),
        };
        observed.observe(Positions::of(processor, surface)?);
        Ok(observed)
    }

    /// Replaces the positions, returning the ones they replace.
    fn observe(&mut self, positions: Positions) -> Positions {
        for (node, address) in positions.nodes() {
            self.seen.insert(node, address.to_owned());
        }
        std::mem::replace(&mut self.positions, positions)
    }
}

/// Applies the operation of `step` to `processor`, then checks its `expect`.
pub fn run(
    processor: &mut MessageProcessor,
    observed: &mut Observed,
    opened: &Opened,
    step: &Map<String, Value>,
    at: &str,
) -> Result<(), String> {
    let op = step
        .get("op")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{at}: a step needs a string `op`"))?;
    let mut allowed = vec!["op", "expect"];
    allowed.extend(inputs(op).ok_or_else(|| format!("{at}: unknown op '{op}'"))?);
    assert_known_keys(step, &allowed, at)?;
    let expect = step
        .get("expect")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{at}: a step needs an `expect` mapping"))?;
    assert_known_keys(expect, &EXPECT_KEYS, at)?;
    let outcome = apply(processor, &observed.positions, op, step, at)?;
    let after = Positions::of(processor, SURFACE)?;
    let before = observed.observe(after);
    let facts = Facts::of(&outcome)?;
    dispatch::check(&outcome, &opened.take(), expect, op == "invoke", at)?;
    check(processor, observed, &before, &facts, expect, at)
}

/// The step keys the operation `op` reads, or `None` for an operation the harness lacks.
fn inputs(op: &str) -> Option<&'static [&'static str]> {
    Some(match op {
        "set_data" => &["path", "value"],
        "write" => &["node", "property", "value"],
        "invoke" => &["node", "property", "metadata"],
        "update_components" => &["components"],
        "remove_component" => &["component_id"],
        "process_messages" => &["messages"],
        "dispose" => &[],
        _ => return None,
    })
}

/// Applies `op`, which `inputs` knows, returning what it produced.
fn apply(
    processor: &mut MessageProcessor,
    positions: &Positions,
    op: &str,
    step: &Map<String, Value>,
    at: &str,
) -> Result<Outcome, String> {
    let input = |key: &str| {
        step.get(key)
            .ok_or_else(|| format!("{at}: `{op}` needs `{key}`"))
    };
    let result = match op {
        "set_data" => {
            let message = json!({"version": "1.0", "updateDataModel": {
                "surfaceId": SURFACE, "path": input("path")?, "value": input("value")?}});
            processor.handle_batch(&json!([message]))
        }
        "write" => {
            let address = text(input("node")?, "node", at)?;
            let node = positions
                .node(address)
                .ok_or_else(|| format!("{at}: '{address}' is not a mounted node"))?;
            let property = text(input("property")?, "property", at)?;
            processor.write(SURFACE, node, property, input("value")?.clone())
        }
        "invoke" => {
            let address = text(input("node")?, "node", at)?;
            let node = positions
                .node(address)
                .ok_or_else(|| format!("{at}: '{address}' is not a mounted node"))?;
            let property = text(input("property")?, "property", at)?;
            processor.invoke(SURFACE, node, property, step.get("metadata").cloned())
        }
        "update_components" => {
            let message = json!({"version": "1.0", "updateComponents": {
                "surfaceId": SURFACE, "components": input("components")?}});
            processor.handle_batch(&json!([message]))
        }
        "remove_component" => {
            let id = text(input("component_id")?, "component_id", at)?;
            processor.remove_component(SURFACE, id)
        }
        "process_messages" => processor.handle_batch(input("messages")?),
        "dispose" => Ok(processor.dispose_surface(SURFACE)),
        other => return Err(format!("{at}: unknown op '{other}'")),
    };
    result.map_err(|err| format!("{at}: `{op}` was refused: {err}"))
}

/// `value` as the text a step key `key` must hold.
fn text<'v>(value: &'v Value, key: &str, at: &str) -> Result<&'v str, String> {
    value
        .as_str()
        .ok_or_else(|| format!("{at}: `{key}` must be a string"))
}

/// What a step changed, by node.
struct Facts {
    /// Props updates per node.
    updates: HashMap<NodeId, u64>,
    /// Metadata updates per node.
    metadata: HashMap<NodeId, u64>,
    /// The nodes made.
    created: BTreeSet<NodeId>,
    /// The nodes destroyed.
    destroyed: Vec<NodeId>,
    /// The `(code, surface)` of each error reported.
    errors: Vec<(String, Option<String>)>,
}

impl Facts {
    fn of(outcome: &Outcome) -> Result<Self, String> {
        let mut facts = Self {
            updates: HashMap::new(),
            metadata: HashMap::new(),
            created: BTreeSet::new(),
            destroyed: Vec::new(),
            errors: outcome
                .errors
                .iter()
                .map(|error| {
                    (
                        error.code().as_str().to_owned(),
                        error.surface_id().map(str::to_owned),
                    )
                })
                .collect(),
        };
        for change in &outcome.changes.nodes {
            match change {
                NodeChange::Created { node, .. } => {
                    facts.created.insert(*node);
                }
                NodeChange::Destroyed { node, .. } => facts.destroyed.push(*node),
                NodeChange::Updated {
                    node,
                    props,
                    metadata,
                    ..
                } => {
                    if !props.is_empty() {
                        *facts.updates.entry(*node).or_default() += 1;
                    }
                    if *metadata {
                        *facts.metadata.entry(*node).or_default() += 1;
                    }
                }
                other => return Err(format!("a node change the harness lacks: {other:?}")),
            }
        }
        Ok(facts)
    }
}

/// Checks every expectation of a step; `before` is the tree the step started from.
fn check(
    processor: &MessageProcessor,
    observed: &Observed,
    before: &Positions,
    facts: &Facts,
    expect: &Map<String, Value>,
    at: &str,
) -> Result<(), String> {
    let after = &observed.positions;
    let nodes = expect
        .get("nodes")
        .ok_or_else(|| format!("{at}: a step needs `nodes`"))?;
    check_nodes(processor, SURFACE, after, nodes, at)?;
    let retained = |counts: &HashMap<NodeId, u64>| -> BTreeMap<String, u64> {
        after
            .nodes()
            .filter(|(node, _)| before.address(*node).is_some())
            .filter_map(|(node, address)| Some((address.to_owned(), *counts.get(&node)?)))
            .collect()
    };
    let none = json!({});
    for (key, counts) in [
        ("emissions", &facts.updates),
        ("metadata_emissions", &facts.metadata),
    ] {
        same_counts(key, &retained(counts), expect.get(key).unwrap_or(&none), at)?;
    }
    if let Some(expected) = expect.get("created_emissions") {
        let created: BTreeMap<String, u64> = after
            .nodes()
            .filter(|(node, _)| facts.created.contains(node))
            .map(|(node, address)| {
                (
                    address.to_owned(),
                    facts.updates.get(&node).copied().unwrap_or(0),
                )
            })
            .collect();
        let listed = expected
            .as_object()
            .ok_or_else(|| format!("{at}: `created_emissions` must be a mapping"))?;
        if let Some(address) = listed
            .keys()
            .find(|address| !created.contains_key(*address))
        {
            return Err(format!("{at}: '{address}' was not created by the step"));
        }
        let positive = created
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .collect();
        same_counts("created_emissions", &positive, expected, at)?;
    }
    // A node made and destroyed by one step was never mounted at a step's end: it has no
    // observed position to count at.
    let mut destroyed = BTreeMap::new();
    for node in &facts.destroyed {
        if facts.created.contains(node) && !observed.seen.contains_key(node) {
            continue;
        }
        let address = observed
            .seen
            .get(node)
            .ok_or_else(|| format!("{at}: a node was destroyed that was never mounted"))?;
        *destroyed.entry(address.clone()).or_default() += 1;
    }
    same_counts(
        "destroyed",
        &destroyed,
        expect.get("destroyed").unwrap_or(&json!({})),
        at,
    )?;
    for address in addresses(expect, "same_nodes", at)? {
        if before.node(&address).is_none() || before.node(&address) != after.node(&address) {
            return Err(format!("{at}: '{address}' is not the node it was"));
        }
    }
    for address in addresses(expect, "replaced_nodes", at)? {
        let (was, is) = (before.node(&address), after.node(&address));
        if was.is_none() || is.is_none() || was == is {
            return Err(format!("{at}: '{address}' was not replaced"));
        }
    }
    if let Some(data) = expect.get("data") {
        check_data(processor, data, at)?;
    }
    if let Some(errors) = expect.get("errors") {
        check_errors(&facts.errors, errors, at)?;
    }
    Ok(())
}

/// The addresses listed under `key`, if any.
fn addresses(expect: &Map<String, Value>, key: &str, at: &str) -> Result<Vec<String>, String> {
    let Some(list) = expect.get(key) else {
        return Ok(Vec::new());
    };
    list.as_array()
        .and_then(|list| {
            list.iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .ok_or_else(|| format!("{at}: `{key}` must be a list of addresses"))
}

/// Fails unless `actual` and the counts `expected` names are the same, a zero count absent.
fn same_counts(
    what: &str,
    actual: &BTreeMap<String, u64>,
    expected: &Value,
    at: &str,
) -> Result<(), String> {
    let listed = expected
        .as_object()
        .ok_or_else(|| format!("{at}: `{what}` must be a mapping"))?;
    let mut wanted = BTreeMap::new();
    for (address, count) in listed {
        let count = count
            .as_u64()
            .ok_or_else(|| format!("{at}: `{what}` counts are whole numbers"))?;
        if count > 0 {
            wanted.insert(address.clone(), count);
        }
    }
    if *actual == wanted {
        Ok(())
    } else {
        Err(format!("{at}: {what} are {actual:?}, expected {wanted:?}"))
    }
}

/// Checks `expected`, the nodes a case lists, against the nodes standing at `positions`.
///
/// The case lists every mounted address; each names only the fields it checks.
pub fn check_nodes(
    processor: &MessageProcessor,
    surface: &str,
    positions: &Positions,
    expected: &Value,
    at: &str,
) -> Result<(), String> {
    let expected = expected
        .as_object()
        .ok_or_else(|| format!("{at}: `nodes` must be a mapping"))?;
    let want: Vec<&str> = expected.keys().map(String::as_str).collect();
    let have: Vec<&str> = positions.addresses().collect();
    let (want_set, have_set): (BTreeSet<_>, BTreeSet<_>) =
        (want.iter().collect(), have.iter().collect());
    if want_set != have_set {
        return Err(format!(
            "{at}: the nodes mounted are {have:?}, expected {want:?}"
        ));
    }
    for (address, fields) in expected {
        let here = format!("{at} node '{address}'");
        let node = positions
            .node(address)
            .and_then(|id| processor.node(surface, id))
            .ok_or_else(|| format!("{here}: not mounted"))?;
        let shown = positions.shown(node)?;
        let fields = fields
            .as_object()
            .ok_or_else(|| format!("{here}: must be a mapping"))?;
        assert_known_keys(fields, &NODE_KEYS, &here)?;
        for (key, want) in fields {
            if key == "props" {
                check_props(&shown["props"], want, &here)?;
            } else if let Some(have) = snapshot::validation(&[node], &node.instance_id, key) {
                if !snapshot::validation_matches(key, &have, want) {
                    return Err(format!("{here}: {key} is {have}, expected {want}"));
                }
            } else if !json_eq(&shown[key.as_str()], want) {
                return Err(format!(
                    "{here}: {key} is {}, expected {want}",
                    shown[key.as_str()]
                ));
            }
        }
    }
    Ok(())
}

/// Each prop `expected` names must be held and equal in full.
fn check_props(actual: &Value, expected: &Value, at: &str) -> Result<(), String> {
    let expected = expected
        .as_object()
        .ok_or_else(|| format!("{at}: `props` must be a mapping"))?;
    for (name, want) in expected {
        match actual.get(name) {
            Some(have) if json_eq(have, want) => {}
            Some(have) => return Err(format!("{at}: prop '{name}' is {have}, expected {want}")),
            None => return Err(format!("{at}: prop '{name}' is not held")),
        }
    }
    Ok(())
}

/// Each data path `expected` names holds exactly its value.
fn check_data(processor: &MessageProcessor, expected: &Value, at: &str) -> Result<(), String> {
    let expected = expected
        .as_object()
        .ok_or_else(|| format!("{at}: `data` must be a mapping"))?;
    let model = processor
        .surface(SURFACE)
        .ok_or_else(|| format!("{at}: the surface is gone"))?
        .data_model();
    for (path, want) in expected {
        let pointer =
            Pointer::parse(path).map_err(|err| format!("{at}: data path '{path}': {err}"))?;
        let have = model.get(&pointer).unwrap_or(&Value::Null);
        if !json_eq(have, want) {
            return Err(format!("{at}: data {path} is {have}, expected {want}"));
        }
    }
    Ok(())
}

/// The errors a step reported are exactly the `{code, surfaceId}` pairs `expected` lists.
fn check_errors(
    actual: &[(String, Option<String>)],
    expected: &Value,
    at: &str,
) -> Result<(), String> {
    let list = expected
        .as_array()
        .ok_or_else(|| format!("{at}: `errors` must be a list"))?;
    let mut wanted = Vec::new();
    for error in list {
        let error = error
            .as_object()
            .ok_or_else(|| format!("{at}: an error is a mapping"))?;
        assert_known_keys(error, &["code", "surfaceId"], at)?;
        let text = |key: &str| error.get(key).and_then(Value::as_str).map(str::to_owned);
        let code = text("code").ok_or_else(|| format!("{at}: an error needs a `code`"))?;
        wanted.push((code, text("surfaceId")));
    }
    if actual == wanted {
        Ok(())
    } else {
        Err(format!("{at}: errors are {actual:?}, expected {wanted:?}"))
    }
}
