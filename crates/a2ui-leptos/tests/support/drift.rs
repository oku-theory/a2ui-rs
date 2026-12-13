//! The drift gate: the vendored suites, the run list and the skip list must agree.

use std::collections::BTreeSet;

use a2ui_conformance::{Case, Skips, upstream_root};

use super::runner::{read_accessibility, read_adapter};

/// The adapter suite's case count when it was last read against the plan.
pub const ADAPTER_CASES: usize = 22;
/// The accessibility suite's case count when it was last read against the plan.
pub const ACCESSIBILITY_CASES: usize = 6;

/// Every way the suites, `run` and `skips` disagree; empty when they agree.
///
/// Each suite has its planned count and action, and every case reads strictly (the accessibility
/// cases name no axe rule but the four with a Rust checker). Every case is either run or skipped,
/// never both, and its name is unique, since the lists key on it; a skip has a reason. Every run
/// name and skip entry names a real case.
pub fn problems(
    adapter: &[Case],
    accessibility_cases: &[Case],
    run: &[&str],
    skips: &Skips,
) -> Vec<String> {
    let mut found = Vec::new();
    for (cases, count, action) in [
        (adapter, ADAPTER_CASES, "render_surface"),
        (
            accessibility_cases,
            ACCESSIBILITY_CASES,
            "accessibility_check",
        ),
    ] {
        if cases.len() != count {
            let suite = cases.first().map_or("a suite", |case| case.suite.as_str());
            found.push(format!(
                "{suite}: {} cases, the plan lists {count}",
                cases.len()
            ));
        }
        found.extend(
            cases
                .iter()
                .filter(|case| case.action != action)
                .map(|case| {
                    format!(
                        "{}: action `{}`, expected `{action}`",
                        case.at(),
                        case.action
                    )
                }),
        );
    }
    found.extend(adapter.iter().filter_map(|case| read_adapter(case).err()));
    found.extend(
        accessibility_cases
            .iter()
            .filter_map(|case| read_accessibility(case).err()),
    );
    let all: Vec<&Case> = adapter.iter().chain(accessibility_cases).collect();
    let mut seen = BTreeSet::new();
    let root = match upstream_root() {
        Ok(root) => root,
        Err(error) => {
            found.push(error);
            return found;
        }
    };
    let mut versioned = Vec::new();
    for case in &all {
        if !seen.insert(case.name.as_str()) {
            found.push(format!("{}: duplicate case name", case.at()));
        }
        let version = case.effective_version(&root);
        let reason = match skips.reason_for(case, &version) {
            Ok(reason) => reason,
            Err(error) => {
                found.push(format!("{}: {error}", case.at()));
                None
            }
        };
        versioned.push((*case, version.ok().flatten()));
        match (run.contains(&case.name.as_str()), reason) {
            (true, Some(_)) => found.push(format!("{}: both run and skipped", case.at())),
            (false, None) => found.push(format!("{}: neither run nor skipped", case.at())),
            (false, Some(reason)) if reason.trim().is_empty() => {
                found.push(format!("{}: skipped with no reason", case.at()));
            }
            _ => {}
        }
    }
    found.extend(
        run.iter()
            .filter(|name| !all.iter().any(|case| case.name == **name))
            .map(|name| format!("run list: `{name}` names no case")),
    );
    let versioned: Vec<(&Case, Option<&str>)> = versioned
        .iter()
        .map(|(case, version)| (*case, version.as_deref()))
        .collect();
    found.extend(
        skips
            .unused(&versioned)
            .into_iter()
            .map(|entry| format!("skips.toml: `{entry}` names no case")),
    );
    found
}

#[cfg(test)]
#[path = "drift_tests.rs"]
mod drift_tests;
