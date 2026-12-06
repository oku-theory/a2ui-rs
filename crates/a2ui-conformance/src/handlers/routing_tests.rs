use speculoos::prelude::*;

use super::*;
use crate::case::parse_suite;

/// A `route_agent_function` case named `t` with the catalog `c`, whose `steps` are indented under it.
fn routing(steps: &str) -> Case {
    let yaml = format!(
        "- name: t\n  action: route_agent_function\n  protocolVersion: \"1.0\"\n  catalogs:\n    - catalogId: c\n      localFunctions: [formatString]\n  surface:\n    catalogId: c\n  steps:\n{steps}"
    );
    parse_suite("core/x.yaml", &yaml).unwrap().remove(0)
}

/// The failure of running `case`, which must fail.
fn failure(case: &Case) -> String {
    run(case).unwrap_err()
}

#[test]
fn run_outbound_in_order_matches_sent_calls() {
    let ordered = routing(
        "    - evaluate: {\"@call\": alpha}\n      expectOutbound:\n        - {\"@call\": alpha, catalogId: c, args: {}}\n    - evaluate: {\"@call\": beta}\n      expectOutbound:\n        - {\"@call\": beta, catalogId: c, args: {}}\n",
    );
    assert_that!(run(&ordered)).is_ok();
    let wrong = routing(
        "    - evaluate: {\"@call\": alpha}\n      expectOutbound:\n        - {\"@call\": beta, catalogId: c, args: {}}\n",
    );
    assert_that!(failure(&wrong)).contains("sent");
}

#[test]
fn run_any_order_flag_accepts_swapped_calls() {
    let swapped = "    - evaluate:\n        \"@call\": formatString\n        args:\n          one: {\"@call\": alpha}\n          two: {\"@call\": beta}\n      outboundInAnyOrder: true\n      expectOutbound:\n        - {\"@call\": beta, catalogId: c, args: {}}\n        - {\"@call\": alpha, catalogId: c, args: {}}\n";
    assert_that!(run(&routing(swapped))).is_ok();
    let strict = swapped.replace("      outboundInAnyOrder: true\n", "");
    assert_that!(failure(&routing(&strict))).contains("sent");
}

#[test]
fn run_step_without_expect_outbound_fails_on_a_send() {
    let sends = routing("    - evaluate: {\"@call\": alpha}\n");
    assert_that!(failure(&sends)).contains("sent");
    let silent = routing("    - evaluate: 1\n      expectValues: [1]\n");
    assert_that!(run(&silent)).is_ok();
}

#[test]
fn run_pending_binding_value_is_null() {
    let case = routing(
        "    - evaluate: {\"@call\": alpha}\n      expectOutbound:\n        - {\"@call\": alpha, catalogId: c, args: {}}\n      expectValues: [null]\n",
    );
    assert_that!(run(&case)).is_ok();
}

#[test]
fn run_check_while_pending_passes() {
    let case = routing(
        "    - evaluate: {\"@call\": alpha}\n      as: check\n      expectOutbound:\n        - {\"@call\": alpha, catalogId: c, args: {}}\n      expectValues: [true]\n",
    );
    assert_that!(run(&case)).is_ok();
}

#[test]
fn run_respond_targets_the_nth_call() {
    let case = routing(
        "    - evaluate: {\"@call\": alpha}\n      expectOutbound:\n        - {\"@call\": alpha, catalogId: c, args: {}}\n    - respond: {call: 0, value: 7}\n      expectValues: [7]\n",
    );
    assert_that!(run(&case)).is_ok();
    let missing = routing("    - respond: {call: 3, value: 7}\n");
    assert_that!(failure(&missing)).contains("no call 3");
}

#[test]
fn run_update_data_resends_with_new_argument() {
    let case = routing(
        "    - evaluate: {\"@call\": alpha, args: {x: {\"@path\": /x}}}\n      expectOutbound:\n        - {\"@call\": alpha, catalogId: c, args: {x: null}}\n    - updateData: {path: /x, value: 2}\n      expectOutbound:\n        - {\"@call\": alpha, catalogId: c, args: {x: 2}}\n",
    );
    assert_that!(run(&case)).is_ok();
}

#[test]
fn run_delete_surface_reports_no_error() {
    let case = routing(
        "    - evaluate: {\"@call\": alpha}\n      expectOutbound:\n        - {\"@call\": alpha, catalogId: c, args: {}}\n    - deleteSurface: true\n",
    );
    assert_that!(run(&case)).is_ok();
}

#[test]
fn run_unknown_step_key_fails_naming_it() {
    let case = routing("    - evaluate: 1\n      surprise: 1\n");
    assert_that!(failure(&case)).contains("surprise");
}

#[test]
fn run_expect_errors_count_mismatch_fails_naming_the_counts() {
    let case =
        routing("    - evaluate: 1\n      expectErrors:\n        - code: EXPRESSION_ERROR\n");
    assert_that!(failure(&case)).contains("reported [], expected 1 errors");
}

#[test]
fn run_check_settled_false_fails_the_expected_true() {
    let case = routing("    - evaluate: false\n      as: check\n      expectValues: [true]\n");
    assert_that!(failure(&case)).contains("values are [Bool(false)]");
}

#[test]
fn run_protocol_version_other_than_one_is_refused() {
    let mut case = routing("    - evaluate: 1\n");
    case.body
        .insert("protocolVersion".to_owned(), Value::from("0.9"));
    assert_that!(failure(&case)).contains("protocolVersion");
}

#[test]
fn run_local_error_after_update_data_is_reported_again() {
    let case = routing(
        "    - evaluate: {\"@path\": /__proto__}\n      expectErrors:\n        - {code: DATA_ERROR}\n    - updateData: {path: /x, value: 2}\n      expectErrors:\n        - {code: DATA_ERROR}\n",
    );
    assert_that!(run(&case)).is_ok();
}

#[test]
fn run_local_error_recurring_on_an_unrelated_step_is_reported_once() {
    let case = routing(
        "    - evaluate: {\"@path\": /__proto__}\n      expectErrors:\n        - {code: DATA_ERROR}\n    - evaluate: 1\n",
    );
    assert_that!(run(&case)).is_ok();
}

#[test]
fn run_case_without_steps_fails() {
    let case = routing("    []\n");
    assert_that!(failure(&case)).contains("no steps");
}

#[test]
fn run_case_whose_steps_expect_nothing_fails() {
    let case = routing("    - evaluate: 1\n");
    assert_that!(failure(&case)).contains("no step expects anything");
}
