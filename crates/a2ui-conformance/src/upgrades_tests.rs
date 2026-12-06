use speculoos::prelude::*;

use super::*;
use crate::case::parse_suite;

const UPGRADES: &str = r#"
[[case]]
name = "a"
fixture = "test_data/node/empty.yaml"
task = 7

[[case]]
name = "b"
fixture = "test_data/node/empty.yaml"
task = 8
"#;

fn cases() -> Vec<Case> {
    parse_suite(
        "core/x.yaml",
        "- {name: a, action: resolve_nodes, fixture: test_data/node/empty.yaml}\n\
         - {name: b, action: resolve_nodes, fixture: test_data/node/empty.yaml}\n\
         - {name: c, action: resolve_nodes, fixture: test_data/node/empty.yaml}\n",
    )
    .unwrap()
}

fn classified<'a>(
    cases: &'a [Case],
    version: &'static str,
) -> Vec<(&'a Case, Option<&'static str>)> {
    cases.iter().map(|case| (case, Some(version))).collect()
}

#[test]
fn problems_a_consistent_list_has_none() {
    let upgrades = Upgrades::parse(UPGRADES).unwrap();
    let skips = Skips::parse(
        "[cases]\nb = \"Plan 5 task 8: templates\"\nc = \"Decision 72: no cyclic node\"\n",
    )
    .unwrap();
    let cases = cases();
    assert_that!(upgrades.problems(&classified(&cases, "0.9.1"), &skips)).is_empty();
}

#[test]
fn problems_an_unlisted_v0_9_case_without_decision_72_is_named() {
    let upgrades = Upgrades::parse(UPGRADES).unwrap();
    let skips = Skips::parse("[cases]\nb = \"Plan 5 task 8\"\n").unwrap();
    let cases = cases();
    let problems = upgrades.problems(&classified(&cases, "0.9.1"), &skips);
    assert_that!(problems).is_equal_to(vec!["c: a v0.9 case with no derived copy".to_owned()]);
}

#[test]
fn problems_a_skip_naming_another_task_is_named() {
    let upgrades = Upgrades::parse(UPGRADES).unwrap();
    let skips = Skips::parse("[cases]\nb = \"Plan 5 task 9\"\nc = \"Decision 72\"\n").unwrap();
    let cases = cases();
    let problems = upgrades.problems(&classified(&cases, "0.9.1"), &skips);
    assert_that!(problems).is_equal_to(vec![
        "b: skipped for a reason without 'Plan 5 task 8'".to_owned(),
    ]);
}

#[test]
fn problems_an_entry_with_a_wrong_fixture_or_no_case_is_named() {
    let upgrades = Upgrades::parse(
        "[[case]]\nname = \"a\"\nfixture = \"test_data/node/pending.yaml\"\ntask = 7\n\
         [[case]]\nname = \"zz\"\nfixture = \"x\"\ntask = 7\n",
    )
    .unwrap();
    let cases = cases();
    let problems = upgrades.problems(&classified(&cases, "0.9.1"), &Skips::default());
    assert_that!(problems).is_equal_to(vec![
        "a: the fixture is not test_data/node/pending.yaml".to_owned(),
        "zz: no such resolve_nodes case".to_owned(),
        "b: a v0.9 case with no derived copy".to_owned(),
        "c: a v0.9 case with no derived copy".to_owned(),
    ]);
}

#[test]
fn problems_a_later_task_copy_that_is_not_skipped_is_named() {
    let upgrades = Upgrades::parse(UPGRADES).unwrap();
    let skips = Skips::parse("[cases]\nc = \"Decision 72\"\n").unwrap();
    let cases = cases();
    let problems = upgrades.problems(&classified(&cases, "0.9.1"), &skips);
    assert_that!(problems).is_equal_to(vec![
        "b: task 8 is not done, so the copy must be skipped by name".to_owned(),
    ]);
}

#[test]
fn problems_a_task_7_copy_that_is_skipped_is_named() {
    let upgrades = Upgrades::parse(UPGRADES).unwrap();
    let skips = Skips::parse(
        "[cases]\na = \"Plan 5 task 7\"\nb = \"Plan 5 task 8\"\nc = \"Decision 72\"\n",
    )
    .unwrap();
    let cases = cases();
    let problems = upgrades.problems(&classified(&cases, "0.9.1"), &skips);
    assert_that!(problems).is_equal_to(vec![
        "a: task 7 is done, so the copy must not be skipped".to_owned(),
    ]);
}

#[test]
fn problems_a_copy_of_a_v1_case_is_named() {
    let upgrades = Upgrades::parse(UPGRADES).unwrap();
    let skips = Skips::parse("[cases]\nb = \"Plan 5 task 8\"\n").unwrap();
    let cases = cases();
    let problems = upgrades.problems(&classified(&cases, "1.0"), &skips);
    assert_that!(problems).is_equal_to(vec![
        "a: not a v0.9 case".to_owned(),
        "b: not a v0.9 case".to_owned(),
    ]);
}
