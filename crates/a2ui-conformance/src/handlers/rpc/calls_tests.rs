use rstest::rstest;
use speculoos::prelude::*;

use super::super::run;
use super::super::tests::rpc;
use super::*;

/// An outbound `fetchData` call `c1` on `main`, then `rest` indented under `args`.
fn call(rest: &str) -> Case {
    rpc(&format!(
        "  args:\n    outboundCall:\n      surfaceId: main\n      functionCallId: c1\n      \
         callFunction: {{\"@call\": fetchData, catalogId: basic, args: {{q: 1}}}}\n{rest}"
    ))
}

const ANSWER: &str = "    inboundResponse:\n      version: \"1.0\"\n      agentFunctionResponse:\n        \
    functionCallId: c1\n        value: {n: 2}\n";

#[test]
fn run_outbound_call_settles_with_inbound_response() {
    let answered = call(&format!(
        "{ANSWER}  expect:\n    correlatedCallId: c1\n    result: {{n: 2}}\n"
    ));
    assert_that!(run(&answered)).is_ok();
}

#[test]
fn run_result_differing_from_the_answer_fails() {
    let wrong = call(&format!(
        "{ANSWER}  expect:\n    correlatedCallId: c1\n    result: {{n: 3}}\n"
    ));
    assert_that!(run(&wrong))
        .is_err()
        .matches(|message| message.contains("result"));
}

#[test]
fn run_correlated_id_differing_fails() {
    let wrong = call(&format!(
        "{ANSWER}  expect:\n    correlatedCallId: c2\n    result: {{n: 2}}\n"
    ));
    assert_that!(run(&wrong))
        .is_err()
        .matches(|message| message.contains("correlatedCallId"));
}

#[test]
fn run_timeout_uses_the_fake_clock() {
    let slow = rpc(
        "  args:\n    outboundCall:\n      surfaceId: main\n      functionCallId: c1\n      \
         timeoutMs: 10\n      callFunction: {\"@call\": slow, catalogId: basic, args: {}}\n  \
         expectError: {code: TIMEOUT}\n",
    );
    assert_that!(run(&slow)).is_ok();
}

#[test]
fn run_call_without_timeout_stays_in_flight_and_expects_no_error() {
    let waiting = call("  expect: {}\n");
    assert_that!(run(&waiting)).is_err();
}

#[test]
fn run_duplicate_id_settles_the_second_call() {
    let twice = call(
        "    secondOutboundCall:\n      surfaceId: main\n      functionCallId: c1\n      \
         callFunction: {\"@call\": fetchData, catalogId: basic, args: {}}\n  \
         expectError: {code: DUPLICATE}\n",
    );
    assert_that!(run(&twice)).is_ok();
}

#[test]
fn run_cancel_settles_the_surface_calls() {
    let cancelled = call("    afterCall: cancel\n  expectError: {code: CANCELLED}\n");
    assert_that!(run(&cancelled)).is_ok();
}

#[test]
fn run_dispose_reports_in_flight_then_disposed() {
    let disposed = call(
        "    afterCall: dispose\n  expect:\n    inFlightError: {code: CANCELLED}\n  \
         expectError: {code: DISPOSED}\n",
    );
    assert_that!(run(&disposed)).is_ok();
}

#[test]
fn run_dispose_without_the_in_flight_expectation_fails() {
    let disposed = call("    afterCall: dispose\n  expectError: {code: DISPOSED}\n");
    assert_that!(run(&disposed))
        .is_err()
        .matches(|message| message.contains("CANCELLED"));
}

#[test]
fn run_no_listener_settles_the_call() {
    let deaf = call("    outboundListener: false\n  expectError: {code: NO_LISTENER}\n");
    assert_that!(run(&deaf)).is_ok();
}

#[test]
fn run_error_code_differing_fails() {
    let wrong = call("    afterCall: cancel\n  expectError: {code: TIMEOUT}\n");
    assert_that!(run(&wrong))
        .is_err()
        .matches(|message| message.contains("TIMEOUT"));
}

#[test]
fn run_late_response_leaves_settled_state_unchanged() {
    let late = rpc(
        "  args:\n    outboundCall:\n      surfaceId: main\n      functionCallId: c1\n      \
         timeoutMs: 10\n      callFunction: {\"@call\": slow, catalogId: basic, args: {}}\n    \
         lateInboundResponse:\n      version: \"1.0\"\n      agentFunctionResponse:\n        \
         functionCallId: c1\n        value: late\n  expect: {lateResponseIgnored: true}\n  \
         expectError: {code: TIMEOUT}\n",
    );
    assert_that!(run(&late)).is_ok();
}

#[test]
fn run_late_response_after_dispose_is_ignored() {
    let late = call(
        "    afterCall: dispose\n    lateInboundResponse:\n      version: \"1.0\"\n      \
         agentFunctionResponse:\n        functionCallId: c1\n        value: late\n  expect:\n    \
         inFlightError: {code: CANCELLED}\n    lateResponseIgnored: true\n  \
         expectError: {code: DISPOSED}\n",
    );
    assert_that!(run(&late)).is_ok();
}

#[rstest]
#[case::unknown_call_key("      bogus: 1\n", "bogus")]
#[case::bad_timeout("      timeoutMs: soon\n", "timeoutMs")]
fn run_malformed_call_fails_naming_the_key(#[case] extra: &str, #[case] key: &str) {
    let bad = rpc(&format!(
        "  args:\n    outboundCall:\n      surfaceId: main\n      functionCallId: c1\n{extra}      \
         callFunction: {{\"@call\": f, catalogId: basic}}\n  expectError: {{code: TIMEOUT}}\n"
    ));
    assert_that!(run(&bad))
        .is_err()
        .matches(|message| message.contains(key));
}

#[test]
fn run_after_call_other_than_cancel_or_dispose_fails() {
    let odd = call("    afterCall: pause\n  expectError: {code: CANCELLED}\n");
    assert_that!(run(&odd))
        .is_err()
        .matches(|message| message.contains("afterCall"));
}

#[test]
fn run_unknown_expect_key_fails() {
    let odd = call("  expect: {bogus: 1}\n");
    assert_that!(run(&odd))
        .is_err()
        .matches(|message| message.contains("bogus"));
}

#[test]
fn make_call_sends_the_function_the_case_names() {
    let mut processor = crate::handlers::harness::processor(
        vec![crate::handlers::harness::catalog("basic", &[], "t").unwrap()],
        crate::handlers::harness::basic_registry("t").unwrap(),
        Arc::new(FixedClock::new(CLOCK_MS)),
        "t",
    )
    .unwrap();
    crate::handlers::harness::create_surface(&mut processor, ("main", "basic", &json!({})), "t")
        .unwrap();
    let call = Call {
        surface: "main".to_owned(),
        id: "c1".to_owned(),
        timeout_ms: None,
        function: mapping(&json!({"@call": "fetchData", "args": {"q": 1}}), "f", "t")
            .unwrap()
            .clone(),
    };

    let made = make(&mut processor, &call, "t").unwrap();
    let Made::Outcome(outcome) = made else {
        panic!("expected an outcome, got a duplicate");
    };
    assert_that!(outcome.outbound).has_length(1);

    let again = make(&mut processor, &call, "t").unwrap();
    assert_that!(matches!(&again, Made::Duplicate(message) if message.contains("c1"))).is_true();
}
