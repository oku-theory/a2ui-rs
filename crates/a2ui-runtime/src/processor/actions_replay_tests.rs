use serde_json::json;
use speculoos::prelude::*;

use super::tests::{actions, asked, data, event, fire, store};
use crate::processor::host_support::{answer, echo, failure, host, lookup, message};
use crate::{Category, ErrorCode, StateLimits};

/// An event whose one context entry holds two identical calls to the agent.
fn twins() -> serde_json::Value {
    event(json!({"v": echo(json!([lookup("x"), lookup("x")]))}))
}

#[test]
fn dispatch_action_twin_calls_in_one_step_are_two_calls_answered_apart() {
    let mut host = host();

    let first = fire(&mut host, &twins());
    let early = host.processor.handle(&answer("a2ui-2", json!(20))).unwrap();
    let last = host.processor.handle(&answer("a2ui-1", json!(10))).unwrap();

    let ids: Vec<_> = asked(&first)
        .iter()
        .map(|c| c["functionCallId"].clone())
        .collect();
    assert_that!(ids).is_equal_to(vec![json!("a2ui-1"), json!("a2ui-2")]);
    assert_that!(early.outbound).is_empty();
    assert_that!(host.processor.actions.len()).is_equal_to(0);
    assert_that!(actions(&last)[0]["context"])
        .is_equal_to(json!({"v": {"catalog": "c", "value": [10, 20]}}));
    assert_that!(host.processor.calls.in_flight()).is_equal_to(0);
}

#[test]
fn dispatch_action_partial_answer_keeps_the_run_parked_and_sends_nothing() {
    let mut host = host();
    fire(&mut host, &twins());

    let early = host.processor.handle(&answer("a2ui-1", json!(10))).unwrap();

    assert_that!(early.outbound).is_empty();
    assert_that!(early.errors).is_empty();
    assert_that!(host.processor.actions.len()).is_equal_to(1);
    assert_that!(host.processor.calls.in_flight()).is_equal_to(1);
}

#[test]
fn dispatch_action_failed_sibling_call_reports_once_and_cancels_the_other() {
    let mut host = host();
    fire(&mut host, &twins());

    let failed = host
        .processor
        .handle(&failure("a2ui-1", "UNAVAILABLE", "down"))
        .unwrap();

    assert_that!(failed.errors).has_length(1);
    assert_that!(failed.errors[0].code()).is_equal_to(ErrorCode::ExpressionError);
    assert_that!(failed.outbound).is_empty();
    assert_that!(failed.settled).has_length(2);
    assert_that!(host.processor.actions.len()).is_equal_to(0);
    assert_that!(host.processor.calls.in_flight()).is_equal_to(0);
}

#[test]
fn dispatch_action_dispose_settles_every_call_of_a_parked_step_once() {
    let mut host = host();
    fire(&mut host, &twins());

    let disposed = host.processor.dispose();

    assert_that!(disposed.settled).has_length(2);
    assert_that!(disposed.errors).is_empty();
    assert_that!(host.processor.actions.len()).is_equal_to(0);
    assert_that!(host.processor.calls.in_flight()).is_equal_to(0);
}

#[test]
fn dispatch_action_delete_surface_drops_the_run_and_its_calls() {
    let mut host = host();
    fire(&mut host, &twins());

    let deleted = host
        .processor
        .handle(&message(
            json!({"version": "1.0", "deleteSurface": {"surfaceId": "main"}}),
        ))
        .unwrap();

    assert_that!(deleted.settled).has_length(2);
    assert_that!(host.processor.actions.len()).is_equal_to(0);
    assert_that!(host.processor.calls.in_flight()).is_equal_to(0);
}

#[test]
fn dispatch_action_local_write_beside_an_agent_call_lands_once_after_the_answer() {
    let mut host = host();
    let step = echo(json!([store("/fresh", json!(7)), lookup("x")]));

    fire(&mut host, &event(json!({"v": step})));
    let before = data(&host, "/fresh");
    let done = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(before).is_none();
    assert_that!(data(&host, "/fresh")).is_equal_to(Some(json!(7)));
    assert_that!(actions(&done)).has_length(1);
    assert_that!(asked(&done)).is_empty();
}

#[test]
fn dispatch_action_resumed_event_keeps_the_dispatch_timestamp() {
    let mut host = host();
    fire(&mut host, &event(json!({"v": lookup("x")})));
    host.clock.advance(5_000);

    let done = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(actions(&done)[0]["timestamp"]).is_equal_to(json!("1970-01-01T00:00:01.000Z"));
}

#[test]
fn dispatch_action_run_below_the_cap_parks_and_the_cap_itself_refuses() {
    let mut host = host();
    host.processor = host
        .processor
        .with_state_limits(StateLimits::default().with_max_pending_calls(2));

    let first = fire(&mut host, &event(json!({"a": lookup("x")})));
    let second = fire(&mut host, &event(json!({"a": lookup("y")})));
    let third = fire(&mut host, &event(json!({"a": lookup("z")})));

    assert_that!(asked(&first)).has_length(1);
    assert_that!(asked(&second)).has_length(1);
    assert_that!(second.errors).is_empty();
    assert_that!(asked(&third)).is_empty();
    assert_that!(third.errors).has_length(1);
    assert_that!(third.errors[0].category()).is_equal_to(Category::Validation);
    assert_that!(third.errors[0].to_string()).contains("pending calls limit of 2");
}
