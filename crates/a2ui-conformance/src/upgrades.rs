//! The derived v1.0 copies of upstream's v0.9.1 `resolve_nodes` cases, from `nodes_upgrade.toml`.

use serde::Deserialize;

use crate::case::Case;
use crate::skips::Skips;

/// The Plan 5 task that runs the derived copies: a copy marked with it is not skipped.
const FIRST_TASK: u32 = 7;

/// The copies a harness derives, one entry per upstream case.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upgrades {
    #[serde(default, rename = "case")]
    cases: Vec<Upgrade>,
}

/// One derived copy: the upstream case, its fixture and the Plan 5 task that turns it on
/// (7 when it runs already).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Upgrade {
    name: String,
    fixture: String,
    task: u32,
}

impl Upgrades {
    /// Parses the TOML text of `nodes_upgrade.toml`.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|err| format!("nodes_upgrade.toml: {err}"))
    }

    /// Whether the upstream case `name` has a derived copy.
    pub fn has(&self, name: &str) -> bool {
        self.cases.iter().any(|entry| entry.name == name)
    }

    /// What is wrong between this list, the upstream `resolve_nodes` cases and `skips`.
    ///
    /// `cases` holds each case with its effective version. Every v0.9.x `resolve_nodes` case is
    /// listed, with its own fixture, or skipped by name for a Decision 72 reason; a listed case
    /// is one upstream has; a copy whose `task` is later than 7 is skipped by name for that task,
    /// and one marked 7 is not skipped.
    pub fn problems(&self, cases: &[(&Case, Option<&str>)], skips: &Skips) -> Vec<String> {
        let mut problems = Vec::new();
        for entry in &self.cases {
            let found = cases
                .iter()
                .find(|(case, _)| case.action == "resolve_nodes" && case.name == entry.name);
            let Some((case, version)) = found else {
                problems.push(format!("{}: no such resolve_nodes case", entry.name));
                continue;
            };
            if case.get("fixture").and_then(|f| f.as_str()) != Some(entry.fixture.as_str()) {
                problems.push(format!(
                    "{}: the fixture is not {}",
                    entry.name, entry.fixture
                ));
            }
            if !version.is_some_and(|version| version.starts_with("0.9")) {
                problems.push(format!("{}: not a v0.9 case", entry.name));
            }
            let mark = format!("Plan 5 task {}", entry.task);
            match (skips.named(&entry.name), entry.task > FIRST_TASK) {
                (Some(reason), true) if !reason.contains(&mark) => problems.push(format!(
                    "{}: skipped for a reason without '{mark}'",
                    entry.name
                )),
                (None, true) => problems.push(format!(
                    "{}: task {} is not done, so the copy must be skipped by name",
                    entry.name, entry.task
                )),
                (Some(_), false) => problems.push(format!(
                    "{}: task {} is done, so the copy must not be skipped",
                    entry.name, entry.task
                )),
                _ => {}
            }
        }
        for (case, version) in cases {
            let old = version.is_some_and(|version| version.starts_with("0.9"));
            if case.action != "resolve_nodes" || !old || self.has(&case.name) {
                continue;
            }
            if !skips
                .named(&case.name)
                .is_some_and(|reason| reason.contains("Decision 72"))
            {
                problems.push(format!("{}: a v0.9 case with no derived copy", case.name));
            }
        }
        problems
    }
}

#[cfg(test)]
#[path = "upgrades_tests.rs"]
mod tests;
