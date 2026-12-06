//! The `resolve_nodes` action: a surface resolved to nodes, driven through operations.
//!
//! A case names a `fixture` (a catalog, initial data and components), asserts the nodes it
//! resolves to, then applies `steps`, asserting after each what changed: nodes by address,
//! `emissions`, `created_emissions`, `same_nodes`, `replaced_nodes`, `destroyed`, `data`,
//! `errors`, and for an `invoke` step the `events` sent and the `functions` (`openUrl` calls) run.
//! The processor resolves nodes under relaxed rules, on the surface `s`.
//!
//! A case on a v0.9.1 fixture runs through [`run_upgraded`], on its derived v1.0 copy.

mod dispatch;
mod positions;
mod step;
mod upgrade;

use std::sync::Arc;

use a2ui_catalog_basic::BasicOptions;
use a2ui_runtime::{Catalog, FixedClock, MessageProcessor, ValidationRules};
use serde_json::{Map, Value, json};

use crate::case::Case;
use crate::handlers::harness;
use crate::keys::{assert_case_keys, assert_known_keys};
use crate::paths::upstream_root;

/// The surface every case works on.
const SURFACE: &str = "s";

const CASE_KEYS: [&str; 3] = ["fixture", "expect", "steps"];
const FIXTURE_KEYS: [&str; 4] = ["catalog", "surface", "data", "components"];

/// Runs a case on its fixture as written, which must be a v1.0 one.
pub fn run(case: &Case) -> Result<(), String> {
    execute(case, false)
}

/// Runs a case on its v1.0 copy: the fixture and the steps upgraded from v0.9.1.
pub fn run_upgraded(case: &Case) -> Result<(), String> {
    execute(case, true)
}

fn execute(case: &Case, upgraded: bool) -> Result<(), String> {
    assert_case_keys(case, &CASE_KEYS)?;
    let at = case.at();
    let mut fixture = read_fixture(case)?;
    let mut steps = steps(case)?;
    if upgraded {
        upgrade::fixture(&mut fixture);
        steps
            .iter_mut()
            .try_for_each(upgrade::step)
            .map_err(|err| format!("{at}: {err}"))?;
    }
    assert_known_keys(&fixture, &FIXTURE_KEYS, &format!("{at} fixture"))?;
    let opened = dispatch::Opened::default();
    let mut processor = processor(&fixture, &opened, &at)?;
    if fixture.get("surface") != Some(&Value::Bool(false)) {
        create_surface(&mut processor, &fixture, &at)?;
    }
    processor.take_changes();
    let mut observed = step::Observed::new(&processor, SURFACE)?;
    let initial = case
        .get("expect")
        .and_then(|expect| expect.get("nodes"))
        .ok_or_else(|| format!("{at}: a case needs `expect.nodes`"))?;
    step::check_nodes(&processor, SURFACE, &observed.positions, initial, &at)?;
    if !opened.take().is_empty() {
        return Err(format!("{at}: a URL was opened before the first step"));
    }
    for (index, step) in steps.iter().enumerate() {
        step::run(
            &mut processor,
            &mut observed,
            &opened,
            step,
            &format!("{at} step {index}"),
        )?;
    }
    Ok(())
}

/// The fixture the case names, read from `conformance/` of the upstream tree.
fn read_fixture(case: &Case) -> Result<Map<String, Value>, String> {
    let path = case
        .get("fixture")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{}: `fixture` must be a string", case.at()))?;
    let file = upstream_root()?.join("conformance").join(path);
    let text =
        std::fs::read_to_string(&file).map_err(|err| format!("{}: {err}", file.display()))?;
    match serde_yaml_ng::from_str(&text).map_err(|err| format!("{}: {err}", file.display()))? {
        Value::Object(fixture) => Ok(fixture),
        _ => Err(format!("{}: a fixture is a mapping", file.display())),
    }
}

/// The case's steps, each a mapping.
fn steps(case: &Case) -> Result<Vec<Map<String, Value>>, String> {
    let Some(steps) = case.get("steps") else {
        return Ok(Vec::new());
    };
    let steps = steps
        .as_array()
        .ok_or_else(|| format!("{}: `steps` must be a list", case.at()))?;
    steps
        .iter()
        .map(|step| {
            step.as_object()
                .cloned()
                .ok_or_else(|| format!("{}: a step must be a mapping", case.at()))
        })
        .collect()
}

/// The catalog the fixture names, read from `conformance/` of the upstream tree.
fn catalog(fixture: &Map<String, Value>, at: &str) -> Result<Catalog, String> {
    let path = fixture
        .get("catalog")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{at}: a fixture needs a `catalog` path"))?;
    let document = crate::paths::read_json(&upstream_root()?.join("conformance").join(path))?;
    Catalog::from_json(&document, None, None)
        .map_err(|err| format!("{at}: catalog '{path}': {err}"))
}

/// A processor resolving nodes over the fixture's catalog, under relaxed rules.
///
/// `openUrl` hands its URLs to `opened`.
fn processor(
    fixture: &Map<String, Value>,
    opened: &dispatch::Opened,
    at: &str,
) -> Result<MessageProcessor, String> {
    let catalog = catalog(fixture, at)?;
    let options = BasicOptions {
        url_opener: Arc::new(opened.clone()),
        ..BasicOptions::default()
    };
    let mut registry = harness::basic_registry_with(options, at)?;
    harness::bind_basic(&mut registry, &catalog, at)?;
    let rules = ValidationRules::strict()
        .allow_orphan_components(true)
        .allow_dangling_references(true)
        .allow_missing_root(true)
        .allow_unknown_elements(true);
    Ok(
        harness::processor(vec![catalog], registry, Arc::new(FixedClock::default()), at)?
            .with_rules(rules)
            .with_nodes(true),
    )
}

/// Creates the surface with the fixture's data and components.
fn create_surface(
    processor: &mut MessageProcessor,
    fixture: &Map<String, Value>,
    at: &str,
) -> Result<(), String> {
    let catalog_id = processor
        .catalogs()
        .iter()
        .next()
        .ok_or_else(|| format!("{at}: the processor holds no catalog"))?
        .id()
        .to_owned();
    let mut create = json!({"surfaceId": SURFACE, "catalogId": catalog_id});
    if let Some(data) = fixture.get("data") {
        create["dataModel"] = data.clone();
    }
    if let Some(components) = fixture
        .get("components")
        .filter(|c| c.as_array().is_some_and(|c| !c.is_empty()))
    {
        create["components"] = components.clone();
    }
    processor
        .handle_batch(&json!([{"version": "1.0", "createSurface": create}]))
        .map(|_| ())
        .map_err(|err| format!("{at}: the fixture's surface was refused: {err}"))
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
