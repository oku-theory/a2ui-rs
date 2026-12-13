use a2ui_conformance::{Case, Skips, parse_suite};
use speculoos::prelude::*;

use super::*;
use crate::support::runner::{
    ACCESSIBILITY_SUITE, ADAPTER_SUITE, RUN, accessibility_cases, adapter_cases,
};
use crate::support::skips::skips;

fn suites() -> (Vec<Case>, Vec<Case>) {
    (adapter_cases().unwrap(), accessibility_cases().unwrap())
}

fn skipping(names: &[&str]) -> Skips {
    let entries: String = names
        .iter()
        .map(|name| format!("{name} = \"a reason\"\n"))
        .collect();
    Skips::parse(&format!("[cases]\n{entries}")).unwrap()
}

fn names(cases: &[Case]) -> Vec<&str> {
    cases.iter().map(|case| case.name.as_str()).collect()
}

#[test]
fn problems_vendored_suites_with_the_run_and_skip_lists_agree() {
    let (adapter, accessibility) = suites();

    let found = problems(&adapter, &accessibility, RUN, &skips().unwrap());

    assert_that!(found).is_equal_to(Vec::<String>::new());
}

#[test]
fn problems_case_neither_run_nor_skipped_is_reported() {
    let (adapter, accessibility) = suites();
    let mut skipped = names(&adapter);
    skipped.extend(names(&accessibility));
    skipped.retain(|name| *name != "tabs_switch_content");

    let found = problems(&adapter, &accessibility, &[], &skipping(&skipped));

    assert_that!(found).is_equal_to(vec![
        "core/adapter_conformance.yaml#tabs_switch_content: neither run nor skipped".to_owned(),
    ]);
}

#[test]
fn problems_case_both_run_and_skipped_is_reported() {
    let (adapter, accessibility) = suites();
    let mut skipped = names(&adapter);
    skipped.extend(names(&accessibility));

    let found = problems(
        &adapter,
        &accessibility,
        &["tabs_switch_content"],
        &skipping(&skipped),
    );

    assert_that!(found).is_equal_to(vec![
        "core/adapter_conformance.yaml#tabs_switch_content: both run and skipped".to_owned(),
    ]);
}

#[test]
fn problems_run_name_of_no_case_is_reported() {
    let (adapter, accessibility) = suites();
    let mut skipped = names(&adapter);
    skipped.extend(names(&accessibility));

    let found = problems(
        &adapter,
        &accessibility,
        &["no_such_case"],
        &skipping(&skipped),
    );

    assert_that!(found).is_equal_to(vec!["run list: `no_such_case` names no case".to_owned()]);
}

#[test]
fn problems_skip_entry_of_no_case_is_reported() {
    let (adapter, accessibility) = suites();
    let mut skipped = names(&adapter);
    skipped.extend(names(&accessibility));
    skipped.push("no_such_case");

    let found = problems(&adapter, &accessibility, &[], &skipping(&skipped));

    assert_that!(found).is_equal_to(vec![
        "skips.toml: `cases.no_such_case` names no case".to_owned(),
    ]);
}

#[test]
fn problems_suite_of_another_count_is_reported() {
    let (mut adapter, accessibility) = suites();
    adapter.pop();
    let mut skipped = names(&adapter);
    skipped.extend(names(&accessibility));

    let found = problems(&adapter, &accessibility, &[], &skipping(&skipped));

    assert_that!(found).is_equal_to(vec![
        "core/adapter_conformance.yaml: 21 cases, the plan lists 22".to_owned(),
    ]);
}

#[test]
fn problems_unknown_axe_rule_is_reported() {
    let (adapter, mut accessibility) = suites();
    let extra = parse_suite(
        ACCESSIBILITY_SUITE,
        r#"
- name: extra
  action: accessibility_check
  messages: []
  assertions:
    axeCore: ["color-contrast"]
"#,
    )
    .unwrap();
    accessibility.pop();
    accessibility.extend(extra);
    let mut skipped = names(&adapter);
    skipped.extend(names(&accessibility));

    let found = problems(&adapter, &accessibility, &[], &skipping(&skipped));

    assert_that!(found).is_equal_to(vec![
        "core/accessibility.yaml#extra#assertions: axe rule `color-contrast` has no Rust checker"
            .to_owned(),
    ]);
}

#[test]
fn problems_case_of_another_action_is_reported() {
    let (adapter, mut accessibility) = suites();
    accessibility[0].action = "render_surface".to_owned();
    let mut skipped = names(&adapter);
    skipped.extend(names(&accessibility));

    let found = problems(&adapter, &accessibility, &[], &skipping(&skipped));

    assert_that!(found).is_equal_to(vec![
        "core/accessibility.yaml#test_accessibility_attributes_plumbing: action `render_surface`, \
         expected `accessibility_check`"
            .to_owned(),
    ]);
}

#[test]
fn problems_adapter_step_that_does_not_read_is_reported() {
    let (mut adapter, accessibility) = suites();
    let broken = parse_suite(
        ADAPTER_SUITE,
        "- name: broken\n  action: render_surface\n  protocolVersion: '1.0'\n  catalogPaths: [catalogs/basic/v1/catalog.json]\n  steps: [{op: shake}]\n",
    )
    .unwrap();
    adapter.pop();
    adapter.extend(broken);
    let mut skipped = names(&adapter);
    skipped.extend(names(&accessibility));

    let found = problems(&adapter, &accessibility, &[], &skipping(&skipped));

    assert_that!(found).is_equal_to(vec![
        "core/adapter_conformance.yaml#broken#steps/0: unknown op `shake`".to_owned(),
    ]);
}

#[test]
fn problems_duplicate_case_name_is_reported() {
    let (mut adapter, accessibility) = suites();
    let copy = adapter[0].clone();
    adapter.pop();
    adapter.push(copy);
    let mut skipped = names(&adapter);
    skipped.extend(names(&accessibility));
    skipped.sort_unstable();
    skipped.dedup();

    let found = problems(&adapter, &accessibility, &[], &skipping(&skipped));

    assert_that!(found).is_equal_to(vec![
        "core/adapter_conformance.yaml#tree_hierarchy_declared_order: duplicate case name"
            .to_owned(),
    ]);
}

#[test]
fn problems_skip_with_a_blank_reason_is_reported() {
    let (adapter, accessibility) = suites();
    let mut skipped = names(&adapter);
    skipped.extend(names(&accessibility));
    skipped.retain(|name| *name != "tabs_switch_content");
    let mut text = String::from("[cases]\ntabs_switch_content = \" \"\n");
    for name in skipped {
        text.push_str(&format!("{name} = \"a reason\"\n"));
    }

    let found = problems(&adapter, &accessibility, &[], &Skips::parse(&text).unwrap());

    assert_that!(found).is_equal_to(vec![
        "core/adapter_conformance.yaml#tabs_switch_content: skipped with no reason".to_owned(),
    ]);
}

#[test]
fn problems_version_entry_skips_the_cases_of_that_version() {
    let (adapter, accessibility) = suites();

    let found = problems(
        &adapter,
        &accessibility,
        &[],
        &Skips::parse("[versions]\n\"1.0\" = \"a reason\"\n").unwrap(),
    );

    assert_that!(found).is_equal_to(Vec::<String>::new());
}
