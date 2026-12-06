use speculoos::prelude::*;

use super::super::run;
use super::super::tests::rpc;
use super::*;

/// A fallback scenario on `main` whose `body` lines are indented under `uiActionFallbackScenario`.
fn scenario(body: &str, expect: &str) -> Case {
    rpc(&format!(
        "  args:\n    uiActionFallbackScenario:\n      surfaceId: main\n      catalogId: store\n{body}  \
         expect:\n{expect}"
    ))
}

const CALL_ASK: &str = "      actionPayload:\n        functionCall: {\"@call\": ask, catalogId: store, args: {k: 1}}\n";

const SENT: &str = "    outboundCall:\n      version: \"1.0\"\n      callAgentFunction:\n        \
    surfaceId: main\n        callFunction: {\"@call\": ask, catalogId: store, args: {k: 1}}\n";

#[test]
fn run_undeclared_function_falls_back_to_the_agent() {
    let routed = scenario(
        &format!("{CALL_ASK}      inboundResponseValue: {{ok: true}}\n"),
        &format!("{SENT}    result: {{ok: true}}\n"),
    );
    assert_that!(run(&routed)).is_ok();
}

#[test]
fn run_sent_call_differing_fails() {
    let wrong = scenario(
        &format!("{CALL_ASK}      inboundResponseValue: 1\n"),
        &(SENT
            .replace("k: 1}}\n", "k: 2}}\n")
            .replace("args: {k: 1}", "args: {k: 2}")
            + "    result: 1\n"),
    );
    assert_that!(run(&wrong))
        .is_err()
        .matches(|message| message.contains("outboundCall"));
}

#[test]
fn run_agent_error_reports_the_call_id_and_keeps_earlier_writes() {
    let halted = scenario(
        "      localFunctions:\n        mark: {returnType: boolean, effect: {setData: {path: /a, \
         value: true}}}\n        finish: {returnType: boolean, effect: {setData: {path: /b, \
         value: true}}}\n      actionPayload:\n        functionCall:\n          \"@call\": finish\n          \
         catalogId: store\n          args:\n            steps:\n              - {\"@call\": mark, \
         catalogId: store, args: {}}\n              - {\"@call\": ask, catalogId: store, args: {k: 1}}\n      \
         inboundResponseError: {code: EXECUTION_ERROR, message: down}\n",
        &format!(
            "{SENT}    dataModel: {{a: true}}\n    surfaceError:\n      code: EXPRESSION_ERROR\n      \
             functionCallId: $outboundCallId\n"
        ),
    );
    assert_that!(run(&halted)).is_ok();
}

#[test]
fn run_action_scenario_registers_set_data_function() {
    let local = scenario(
        "      localFunctions:\n        mark: {returnType: boolean, effect: {setData: {path: /a, \
         value: 7}}}\n      actionPayload:\n        functionCall: {\"@call\": mark, catalogId: store, \
         args: {}}\n",
        "    dataModel: {a: 7}\n",
    );
    assert_that!(run(&local)).is_ok();
}

#[test]
fn run_data_model_differing_fails() {
    let local = scenario(
        "      localFunctions:\n        mark: {returnType: boolean, effect: {setData: {path: /a, \
         value: 7}}}\n      actionPayload:\n        functionCall: {\"@call\": mark, catalogId: store, \
         args: {}}\n",
        "    dataModel: {a: 8}\n",
    );
    assert_that!(run(&local))
        .is_err()
        .matches(|message| message.contains("dataModel"));
}

#[test]
fn run_error_expected_but_the_agent_answers_with_a_value_fails() {
    let wrong = scenario(
        &format!("{CALL_ASK}      inboundResponseValue: 1\n"),
        &format!("{SENT}    surfaceError: {{code: EXPRESSION_ERROR}}\n"),
    );
    assert_that!(run(&wrong)).is_err();
}

#[test]
fn run_scenario_needs_a_response_for_the_call_it_sent() {
    let silent = scenario(CALL_ASK, &format!("{SENT}    result: 1\n"));
    assert_that!(run(&silent))
        .is_err()
        .matches(|message| message.contains("inboundResponse"));
}

#[test]
fn run_unknown_scenario_key_fails_naming_it() {
    let odd = scenario(
        &format!("{CALL_ASK}      bogus: 1\n"),
        &format!("{SENT}    result: 1\n"),
    );
    assert_that!(run(&odd))
        .is_err()
        .matches(|message| message.contains("bogus"));
}

#[test]
fn run_case_expecting_only_the_sent_call_fails() {
    let bare = scenario(&format!("{CALL_ASK}      inboundResponseValue: 1\n"), SENT);
    assert_that!(run(&bare))
        .is_err()
        .matches(|message| message.contains("expect.result"));
}
