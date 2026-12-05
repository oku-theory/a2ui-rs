use rstest::rstest;
use speculoos::prelude::*;

use super::*;
use crate::case::parse_suite;

/// A `handle_rpc` case named `t` whose `body` lines are indented under it.
pub(super) fn rpc(body: &str) -> Case {
    let yaml =
        format!("- name: t\n  catalog: {{protocolVersion: \"1.0\"}}\n  action: handle_rpc\n{body}");
    parse_suite("core/x.yaml", &yaml).unwrap().remove(0)
}

fn fails_with(case: &Case, text: &str) {
    assert_that!(run(case))
        .is_err()
        .matches(|message| message.contains(text));
}

#[test]
fn run_two_scenarios_in_one_case_fails() {
    let both = rpc(
        "  args:\n    message: {version: \"1.0\"}\n    outboundCall: {surfaceId: s}\n  expect: {}\n",
    );
    fails_with(&both, "exactly one");
}

#[test]
fn run_message_case_carrying_another_scenarios_key_fails_naming_it() {
    let stray =
        rpc("  args:\n    message: {version: \"1.0\"}\n    afterCall: cancel\n  expect: {}\n");
    fails_with(&stray, "afterCall");
}

#[test]
fn run_no_scenario_fails() {
    fails_with(&rpc("  args: {}\n  expect: {}\n"), "exactly one");
}

#[test]
fn run_missing_args_fails() {
    fails_with(&rpc("  expect: {}\n"), "args");
}

#[test]
fn run_unknown_arg_key_fails_naming_it() {
    let odd = rpc("  args:\n    message: {}\n    bogus: 1\n  expect: {}\n");
    fails_with(&odd, "bogus");
}

#[test]
fn run_unknown_case_key_fails_naming_it() {
    let odd = rpc("  args: {message: {}}\n  bogus: 1\n");
    fails_with(&odd, "bogus");
}

#[test]
fn run_catalog_of_another_protocol_version_fails() {
    let yaml = "- name: t\n  catalog: {protocolVersion: \"0.9\"}\n  action: handle_rpc\n  \
                args: {message: {}}\n";
    let old = parse_suite("core/x.yaml", yaml).unwrap().remove(0);
    fails_with(&old, "protocolVersion");
}

#[test]
fn run_ui_binding_scenario_fails_as_unsupported() {
    let binding = rpc("  args:\n    uiBindingScenario: {surfaceId: s}\n  expect: {}\n");
    fails_with(&binding, "uiBindingScenario");
}

#[rstest]
#[case::plain("  expect: {}\n", false)]
#[case::string("  expect: x\n", true)]
fn expect_must_be_a_mapping(#[case] expect: &str, #[case] fails: bool) {
    let case = rpc(&format!("  args: {{outboundCall: 5}}\n{expect}"));
    assert_that!(expectations(&case, &["x"], "at").is_err()).is_equal_to(fails);
}
