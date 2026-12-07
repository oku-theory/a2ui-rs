use speculoos::prelude::*;

use super::super::run;
use super::super::tests::rpc;
use super::*;

const ASK: &str = "{\"@call\": ask, catalogId: store, args: {k: 1}}";

/// A binding scenario on `main` whose `body` lines are indented under `uiBindingScenario`.
fn scenario(body: &str, expect: &str) -> Case {
    rpc(&format!(
        "  args:\n    uiBindingScenario:\n      surfaceId: main\n      catalogId: store\n{body}  \
         expect:\n{expect}"
    ))
}

fn text_root(answer: &str) -> String {
    format!("      component: {{id: root, component: Text, text: {ASK}}}\n{answer}")
}

const SENT: &str = "    outboundCall:\n      version: \"1.0\"\n      callAgentFunction:\n        \
    surfaceId: main\n        callFunction: {\"@call\": ask, catalogId: store, args: {k: 1}}\n";

#[test]
fn run_binding_is_null_until_the_agent_answers() {
    let case = scenario(
        &text_root("      inboundResponseValue: hello\n"),
        &format!("    initialValue: null\n{SENT}    resolvedValue: hello\n"),
    );
    assert_that!(run(&case)).is_ok();
}

#[test]
fn run_resolved_value_differing_fails() {
    let case = scenario(
        &text_root("      inboundResponseValue: hello\n"),
        &format!("{SENT}    resolvedValue: bye\n"),
    );
    assert_that!(run(&case))
        .is_err()
        .matches(|message| message.contains("root.text is \"hello\""));
}

#[test]
fn run_initial_value_differing_fails() {
    let case = scenario(
        &text_root("      inboundResponseValue: hello\n"),
        &format!("    initialValue: hello\n{SENT}"),
    );
    assert_that!(run(&case))
        .is_err()
        .matches(|message| message.contains("root.text is null"));
}

#[test]
fn run_failed_answer_keeps_siblings_and_reports_the_call() {
    let case = scenario(
        &format!(
            "      components:\n        - {{id: root, component: Column, children: [a, b]}}\n        \
             - {{id: a, component: Text, text: {ASK}}}\n        - {{id: b, component: Text, text: kept}}\n      \
             observe: {{componentId: a, property: text}}\n      \
             inboundResponseError: {{code: EXECUTION_ERROR, message: down}}\n"
        ),
        &format!(
            "{SENT}    resolvedValue: null\n    siblings:\n      b: {{text: kept}}\n    \
             surfaceError: {{code: EXPRESSION_ERROR, functionCallId: $outboundCallId}}\n"
        ),
    );
    assert_that!(run(&case)).is_ok();
}

#[test]
fn run_sibling_differing_fails() {
    let case = scenario(
        &format!(
            "      components:\n        - {{id: root, component: Column, children: [a, b]}}\n        \
             - {{id: a, component: Text, text: {ASK}}}\n        - {{id: b, component: Text, text: kept}}\n      \
             observe: {{componentId: a, property: text}}\n      inboundResponseValue: x\n"
        ),
        &format!("{SENT}    siblings:\n      b: {{text: changed}}\n"),
    );
    assert_that!(run(&case))
        .is_err()
        .matches(|message| message.contains("b.text is \"kept\""));
}

#[test]
fn run_failed_check_condition_invalidates_the_rule() {
    let case = scenario(
        &format!(
            "      component:\n        id: root\n        component: TextField\n        label: Name\n        \
             value: ada\n        checks:\n          - {{condition: {ASK}, message: Taken}}\n      \
             inboundResponseError: {{code: EXECUTION_ERROR, message: down}}\n"
        ),
        &format!(
            "{SENT}    validationResult: {{valid: false, message: Taken, severity: error}}\n    \
             surfaceError: {{code: EXPRESSION_ERROR, functionCallId: $outboundCallId}}\n"
        ),
    );
    assert_that!(run(&case)).is_ok();
}

#[test]
fn run_validation_result_differing_fails() {
    let case = scenario(
        &format!(
            "      component:\n        id: root\n        component: TextField\n        label: Name\n        \
             value: ada\n        checks:\n          - {{condition: {ASK}, message: Taken}}\n      \
             inboundResponseError: {{code: EXECUTION_ERROR, message: down}}\n"
        ),
        &format!(
            "{SENT}    validationResult: {{valid: false, message: Other}}\n    \
             surfaceError: {{code: EXPRESSION_ERROR, functionCallId: $outboundCallId}}\n"
        ),
    );
    assert_that!(run(&case))
        .is_err()
        .matches(|message| message.contains("validationResult is"));
}

#[test]
fn run_component_and_components_together_fail() {
    let case = scenario(
        "      component: {id: root, component: Text, text: x}\n      components: []\n",
        "    resolvedValue: x\n",
    );
    assert_that!(run(&case))
        .is_err()
        .matches(|message| message.contains("`component`"));
}

#[test]
fn run_unknown_scenario_key_fails_naming_it() {
    let case = scenario(
        &text_root("      bogus: 1\n      inboundResponseValue: x\n"),
        SENT,
    );
    assert_that!(run(&case))
        .is_err()
        .matches(|message| message.contains("bogus"));
}

#[test]
fn run_mount_that_sends_no_call_fails() {
    let case = scenario(
        "      component: {id: root, component: Text, text: x}\n      inboundResponseValue: x\n",
        "    resolvedValue: x\n",
    );
    assert_that!(run(&case))
        .is_err()
        .matches(|message| message.contains("sent no call"));
}
