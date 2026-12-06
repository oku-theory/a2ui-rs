use rstest::rstest;
use serde_json::{Map, Value, json};
use speculoos::prelude::*;

use crate::processor::Pass;
use crate::processor::host_support::{
    Host, answer, call_message, echo, failure, host, lookup, sent,
};
use crate::rpc::CallFailure;
use crate::{Category, ErrorCode, StateLimits};

/// The call `lookup("x")` as the map `call_agent` takes.
fn call() -> Map<String, Value> {
    lookup("x").as_object().cloned().unwrap_or_default()
}

/// Sends `id` on `main` with the default deadline and drops the outcome.
fn send(host: &mut Host, id: &str) {
    host.processor
        .call_agent("main", id, &call(), None)
        .unwrap();
}

/// The one failure code `outcome` settled, which must hold exactly one settled call.
fn failed_code(outcome: &crate::Outcome) -> String {
    assert_that!(outcome.settled).has_length(1);
    outcome.settled[0]
        .result
        .as_ref()
        .err()
        .map(|failure| failure.code().to_owned())
        .unwrap_or_default()
}

#[test]
fn call_agent_sends_the_call_and_holds_it_pending() {
    let mut host = host();

    let outcome = host
        .processor
        .call_agent("main", "c1", &call(), Some(5))
        .unwrap();

    let messages = sent(&outcome);
    assert_that!(messages).has_length(1);
    assert_that!(messages[0]["callAgentFunction"]["functionCallId"]).is_equal_to(json!("c1"));
    assert_that!(outcome.settled).is_empty();
    assert_that!(host.processor.next_deadline_ms()).is_equal_to(Some(1_005));
}

#[test]
fn call_agent_response_settles_with_the_value() {
    let mut host = host();
    send(&mut host, "c1");

    let outcome = host
        .processor
        .handle(&answer("c1", json!({"n": 1})))
        .unwrap();

    assert_that!(outcome.settled).has_length(1);
    assert_that!(outcome.settled[0].function_call_id.as_str()).is_equal_to("c1");
    assert_that!(outcome.settled[0].surface_id.as_str()).is_equal_to("main");
    assert_that!(outcome.settled[0].result.as_ref().ok()).is_equal_to(Some(&json!({"n": 1})));
    assert_that!(outcome.errors).is_empty();
    assert_that!(host.processor.next_deadline_ms()).is_none();
}

#[test]
fn response_with_unknown_id_is_ignored() {
    let mut host = host();

    let outcome = host.processor.handle(&answer("nope", json!(1))).unwrap();

    assert_that!(outcome.settled).is_empty();
    assert_that!(outcome.errors).is_empty();
    assert_that!(outcome.outbound).is_empty();
}

#[test]
fn response_with_error_settles_failed_and_reports_one_error_with_the_call_id() {
    let mut host = host();
    send(&mut host, "c1");

    let outcome = host.processor.handle(&failure("c1", "E", "no")).unwrap();

    assert_that!(failed_code(&outcome)).is_equal_to("E".to_owned());
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::ExpressionError);
    assert_that!(outcome.errors[0].function_call_id()).is_equal_to(Some("c1"));
    assert_that!(outcome.errors[0].surface_id()).is_equal_to(Some("main"));
}

#[test]
fn response_error_message_is_escaped() {
    let mut host = host();
    send(&mut host, "c1");

    let outcome = host
        .processor
        .handle(&failure("c1", "E", "line\nbreak"))
        .unwrap();

    let message = outcome.settled[0]
        .result
        .as_ref()
        .err()
        .map(CallFailure::message);
    assert_that!(message.unwrap_or_default().contains('\n')).is_false();
}

#[test]
fn call_agent_cancel_ends_calls_of_the_surface_with_cancelled_and_no_error() {
    let mut host = host();
    send(&mut host, "c1");
    host.processor
        .call_agent("other", "c2", &call(), Some(5))
        .unwrap();

    let outcome = host.processor.cancel_surface_calls("main");

    assert_that!(failed_code(&outcome)).is_equal_to(CallFailure::CANCELLED.to_owned());
    assert_that!(outcome.settled[0].function_call_id.as_str()).is_equal_to("c1");
    assert_that!(outcome.errors).is_empty();
    assert_that!(host.processor.next_deadline_ms().is_some()).is_true();
}

#[test]
fn deleting_a_surface_cancels_its_calls() {
    let mut host = host();
    send(&mut host, "c1");

    let outcome = host
        .processor
        .handle(&crate::processor::host_support::message(
            json!({"version": "1.0", "deleteSurface": {"surfaceId": "main"}}),
        ))
        .unwrap();

    assert_that!(failed_code(&outcome)).is_equal_to(CallFailure::CANCELLED.to_owned());
}

#[test]
fn deleting_a_surface_drops_the_runs_waiting_on_its_calls() {
    let mut host = host();
    host.processor
        .handle(&call_message("k1", Some("main"), echo(lookup("x"))))
        .unwrap();

    let deleted = host
        .processor
        .handle(&crate::processor::host_support::message(
            json!({"version": "1.0", "deleteSurface": {"surfaceId": "main"}}),
        ))
        .unwrap();
    let late = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(deleted.outbound).is_empty();
    assert_that!(host.processor.runs.is_empty()).is_true();
    assert_that!(late.outbound).is_empty();
    assert_that!(late.settled).is_empty();
}

#[test]
fn dispose_cancels_calls_and_drops_runs_then_refuses_new_ones() {
    let mut host = host();
    send(&mut host, "c1");
    host.processor
        .handle(&call_message("k1", Some("main"), echo(lookup("x"))))
        .unwrap();

    let outcome = host.processor.dispose();
    let after = host
        .processor
        .call_agent("main", "c9", &call(), None)
        .unwrap();

    assert_that!(outcome.settled).has_length(2);
    assert_that!(outcome.outbound).is_empty();
    assert_that!(failed_code(&after)).is_equal_to(CallFailure::DISPOSED.to_owned());
    assert_that!(host.processor.next_deadline_ms()).is_none();
}

#[test]
fn expire_before_the_deadline_settles_nothing() {
    let mut host = host();
    host.processor
        .call_agent("main", "c1", &call(), Some(100))
        .unwrap();
    host.clock.advance(99);

    let outcome = host.processor.expire();

    assert_that!(outcome.settled).is_empty();
}

#[test]
fn expire_at_the_deadline_settles_timeout_and_reports_no_error() {
    let mut host = host();
    host.processor
        .call_agent("main", "c1", &call(), Some(100))
        .unwrap();
    host.clock.advance(100);

    let outcome = host.processor.expire();

    assert_that!(failed_code(&outcome)).is_equal_to(CallFailure::TIMEOUT.to_owned());
    assert_that!(outcome.errors).is_empty();
    assert_that!(host.processor.next_deadline_ms()).is_none();
}

#[test]
fn default_timeout_applies_when_a_call_gives_none() {
    let mut host = host();
    host.processor = host.processor.with_default_timeout_ms(40);
    send(&mut host, "c1");

    let early = host.processor.next_deadline_ms();
    host.clock.advance(40);
    let outcome = host.processor.expire();

    assert_that!(early).is_equal_to(Some(1_040));
    assert_that!(failed_code(&outcome)).is_equal_to(CallFailure::TIMEOUT.to_owned());
}

#[test]
fn next_deadline_is_the_earliest() {
    let mut host = host();
    host.processor
        .call_agent("main", "c1", &call(), Some(500))
        .unwrap();
    host.processor
        .call_agent("main", "c2", &call(), Some(200))
        .unwrap();

    assert_that!(host.processor.next_deadline_ms()).is_equal_to(Some(1_200));
}

#[rstest]
#[case::timeout(0)]
#[case::cancel(1)]
#[case::dispose(2)]
fn late_response_after_the_call_ended_is_ignored(#[case] ending: u8) {
    let mut host = host();
    host.processor
        .call_agent("main", "c1", &call(), Some(10))
        .unwrap();
    match ending {
        0 => {
            host.clock.advance(10);
            host.processor.expire();
        }
        1 => {
            host.processor.cancel_surface_calls("main");
        }
        _ => {
            host.processor.dispose();
        }
    }

    let late = host.processor.handle(&answer("c1", json!(1))).unwrap();

    assert_that!(late.settled).is_empty();
    assert_that!(late.errors).is_empty();
}

#[test]
fn call_agent_with_an_id_in_flight_is_refused_and_leaves_the_call_live() {
    let mut host = host();
    send(&mut host, "c1");

    let error = host
        .processor
        .call_agent("main", "c1", &call(), None)
        .unwrap_err();
    let answered = host.processor.handle(&answer("c1", json!(1))).unwrap();

    assert_that!(error.is_duplicate_call_id()).is_true();
    assert_that!(error.function_call_id()).is_equal_to(Some("c1"));
    assert_that!(answered.settled).has_length(1);
    assert_that!(answered.settled[0].result.is_ok()).is_true();
}

#[test]
fn cancel_surface_calls_forgets_the_answers_kept_for_the_surface() {
    let mut host = host();
    host.processor
        .evaluate_reactive("main", &lookup("x"), Pass::First)
        .unwrap();
    host.processor.handle(&answer("a2ui-1", json!(7))).unwrap();

    host.processor.cancel_surface_calls("main");
    let again = host
        .processor
        .evaluate_reactive("main", &lookup("x"), Pass::First)
        .unwrap();

    assert_that!(again.pending).is_true();
    assert_that!(sent(&again.outcome)).has_length(1);
}

#[test]
fn call_agent_with_an_id_in_flight_after_dispose_settles_disposed() {
    let mut host = host();
    send(&mut host, "c1");
    host.processor.dispose();

    let outcome = host
        .processor
        .call_agent("main", "c1", &call(), None)
        .unwrap();

    assert_that!(failed_code(&outcome)).is_equal_to(CallFailure::DISPOSED.to_owned());
}

#[test]
fn call_agent_with_an_id_in_flight_without_routing_settles_no_listener() {
    let mut host = host();
    send(&mut host, "c1");
    host.processor = host.processor.with_agent_routing(false);

    let outcome = host
        .processor
        .call_agent("main", "c1", &call(), None)
        .unwrap();

    assert_that!(failed_code(&outcome)).is_equal_to(CallFailure::NO_LISTENER.to_owned());
}

#[test]
fn call_agent_without_routing_settles_no_listener() {
    let mut host = host();
    host.processor = host.processor.with_agent_routing(false);

    let outcome = host
        .processor
        .call_agent("main", "c1", &call(), None)
        .unwrap();

    assert_that!(failed_code(&outcome)).is_equal_to(CallFailure::NO_LISTENER.to_owned());
    assert_that!(outcome.outbound).is_empty();
}

#[test]
fn call_agent_for_an_unknown_surface_is_an_error() {
    let mut host = host();

    let error = host
        .processor
        .call_agent("nowhere", "c1", &call(), None)
        .unwrap_err();

    assert_that!(error.category()).is_equal_to(Category::Integrity);
}

#[test]
fn call_agent_past_the_cap_is_a_state_limit_error() {
    let mut host = host();
    host.processor = host
        .processor
        .with_state_limits(StateLimits::default().with_max_pending_calls(1));
    send(&mut host, "c1");

    let error = host
        .processor
        .call_agent("main", "c2", &call(), None)
        .unwrap_err();

    assert_that!(error.category()).is_equal_to(Category::Validation);
}

#[rstest]
#[case::empty("")]
#[case::bad_characters("a b")]
#[case::too_long(&"p".repeat(33))]
fn call_id_prefix_that_is_malformed_is_refused(#[case] prefix: &str) {
    let error = host().processor.with_call_id_prefix(prefix).unwrap_err();

    assert_that!(error.category()).is_equal_to(Category::Validation);
}

#[test]
fn call_id_prefix_names_the_calls_the_processor_sends() {
    let mut host = host();
    host.processor = host.processor.with_call_id_prefix("app").unwrap();

    let outcome = host
        .processor
        .handle(&call_message("k1", Some("main"), echo(lookup("x"))))
        .unwrap();

    assert_that!(sent(&outcome)[0]["callAgentFunction"]["functionCallId"])
        .is_equal_to(json!("app-1"));
}

#[test]
fn batch_merges_a_non_empty_outcome_per_message_in_order() {
    let mut host = host();
    let batch = json!([
        {"version": "1.0", "createSurface": {"surfaceId": "s2", "catalogId": "c"}},
        {"version": "1.0", "callRendererFunction": {
            "functionCallId": "k1", "callFunction": echo(json!(1))}},
        {"version": "1.0", "callRendererFunction": {
            "functionCallId": "k2", "callFunction": echo(json!(2))}},
    ]);

    let outcome = host.processor.handle_batch(&batch).unwrap();

    let ids: Vec<Value> = sent(&outcome)
        .iter()
        .map(|m| m["rendererFunctionResponse"]["functionCallId"].clone())
        .collect();
    assert_that!(ids).is_equal_to(vec![json!("k1"), json!("k2")]);
    assert_that!(host.processor.surface("s2").is_some()).is_true();
}
