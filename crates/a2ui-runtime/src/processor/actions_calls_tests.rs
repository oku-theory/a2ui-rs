use serde_json::{Value, json};
use speculoos::prelude::*;

use super::tests::{actions, asked, boom, data, event, fire, store};
use crate::processor::host_support::{answer, failure, host, lookup, message};
use crate::{ErrorCode, Outcome, StateLimits};

#[test]
fn dispatch_action_context_resolves_in_order_one_call_at_a_time() {
    let mut host = host();
    let context = json!({"rate": lookup("fx"), "stock": lookup("sku")});

    let first = fire(&mut host, &event(context));
    let second = host
        .processor
        .handle(&answer("a2ui-1", json!(1.5)))
        .unwrap();
    let third = host.processor.handle(&answer("a2ui-2", json!(4))).unwrap();

    assert_that!(
        asked(&first)
            .iter()
            .map(|c| c["callFunction"]["args"]["q"].clone())
            .collect::<Vec<_>>()
    )
    .is_equal_to(vec![json!("fx")]);
    assert_that!(actions(&first)).is_empty();
    assert_that!(
        asked(&second)
            .iter()
            .map(|c| c["callFunction"]["args"]["q"].clone())
            .collect::<Vec<_>>()
    )
    .is_equal_to(vec![json!("sku")]);
    assert_that!(actions(&second)).is_empty();
    assert_that!(actions(&third)[0]["context"]).is_equal_to(json!({"rate": 1.5, "stock": 4}));
}

#[test]
fn dispatch_action_context_stops_at_the_first_failure() {
    let mut host = host();
    let context = json!({"rate": lookup("fx"), "stock": lookup("sku")});
    fire(&mut host, &event(context));

    let failed = host
        .processor
        .handle(&failure("a2ui-1", "UNAVAILABLE", "no rate"))
        .unwrap();
    let late = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(failed.outbound).is_empty();
    assert_that!(failed.errors).has_length(1);
    assert_that!(failed.errors[0].code()).is_equal_to(ErrorCode::ExpressionError);
    assert_that!(failed.errors[0].function_call_id()).is_equal_to(Some("a2ui-1"));
    assert_that!(late.outbound).is_empty();
    assert_that!(host.processor.calls.in_flight()).is_equal_to(0);
}

#[test]
fn dispatch_action_event_waits_then_dispatches_with_every_answer() {
    let mut host = host();
    let action = json!({"event": {"name": "go",
        "userMessage": {"@call": "lookup", "args": {"q": "msg"}},
        "context": {"k": lookup("val"), "plain": 1}}});

    let first = fire(&mut host, &action);
    let second = host
        .processor
        .handle(&answer("a2ui-1", json!("hello")))
        .unwrap();
    let third = host.processor.handle(&answer("a2ui-2", json!(7))).unwrap();

    assert_that!(asked(&first)).has_length(1);
    assert_that!(asked(&second)).has_length(1);
    let body = &actions(&third)[0];
    assert_that!(body["userMessage"]).is_equal_to(json!("hello"));
    assert_that!(body["context"]).is_equal_to(json!({"k": 7, "plain": 1}));
}

#[test]
fn dispatch_action_event_after_delete_surface_sends_nothing_and_reports_nothing() {
    let mut host = host();
    fire(&mut host, &event(json!({"rate": lookup("fx")})));

    let deleted = host
        .processor
        .handle(&message(
            json!({"version": "1.0", "deleteSurface": {"surfaceId": "main"}}),
        ))
        .unwrap();
    let late = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(deleted.outbound).is_empty();
    assert_that!(deleted.errors).is_empty();
    assert_that!(late.outbound).is_empty();
    assert_that!(late.errors).is_empty();
}

#[test]
fn dispatch_action_agent_function_in_action_sends_each_time() {
    let mut host = host();
    let action = event(json!({"a": lookup("x"), "b": lookup("x")}));

    let first = fire(&mut host, &action);
    let second = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();
    let third = fire(&mut host, &action);

    let ids = |outcome: &Outcome| -> Vec<Value> {
        asked(outcome)
            .iter()
            .map(|c| c["functionCallId"].clone())
            .collect()
    };
    assert_that!(ids(&first)).is_equal_to(vec![json!("a2ui-1")]);
    assert_that!(ids(&second)).is_equal_to(vec![json!("a2ui-2")]);
    assert_that!(ids(&third)).is_equal_to(vec![json!("a2ui-3")]);
}

#[test]
fn dispatch_action_failed_step_keeps_earlier_writes() {
    let mut host = host();
    let context = json!({"a": store("/n", json!(7)), "b": boom(), "c": lookup("never")});

    let outcome = fire(&mut host, &event(context));

    assert_that!(data(&host, "/n")).is_equal_to(Some(json!(7)));
    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::ExecutionError);
}

#[test]
fn dispatch_action_failed_step_keeps_the_writes_of_the_calls_that_completed() {
    let mut host = host();
    let step = json!({"@call": "echo", "args": {"value": [store("/n", json!(7)), boom()]}});

    let outcome = fire(&mut host, &event(json!({"a": step})));

    assert_that!(data(&host, "/n")).is_equal_to(Some(json!(7)));
    assert_that!(outcome.errors).has_length(1);
}

#[test]
fn dispatch_action_function_that_fails_after_writing_leaves_no_write() {
    let mut host = host();
    let spoil = json!({"@call": "spoil", "catalogId": "f"});

    let outcome = fire(&mut host, &event(json!({"a": spoil})));

    assert_that!(data(&host, "/n")).is_equal_to(Some(json!(3)));
    assert_that!(outcome.errors).has_length(1);
}

#[test]
fn dispatch_action_step_waiting_for_the_agent_keeps_the_writes_of_a_call_that_failed_before() {
    let mut host = host();
    let step = json!({"@call": "echo", "args": {"value": [store("/n", json!(7)), lookup("x")]}});

    let waiting = fire(&mut host, &event(json!({"a": step})));
    let failed = host
        .processor
        .handle(&crate::processor::host_support::failure(
            "a2ui-1",
            "EXECUTION_ERROR",
            "down",
        ))
        .unwrap();

    assert_that!(waiting.errors).is_empty();
    assert_that!(data(&host, "/n")).is_equal_to(Some(json!(7)));
    assert_that!(failed.errors).has_length(1);
}

#[rstest::rstest]
#[case::number_path(json!({"@path": "/n"}))]
#[case::literal_number(json!({"@call": "echo", "args": {"value": 1}}))]
fn dispatch_action_user_message_that_resolves_to_a_non_string_is_an_invalid_action(
    #[case] message: Value,
) {
    let mut host = host();

    let outcome = fire(
        &mut host,
        &json!({"event": {"name": "go", "userMessage": message}}),
    );

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::InvalidAction);
}

#[test]
fn dispatch_action_user_message_answered_with_a_number_is_an_invalid_action() {
    let mut host = host();
    fire(
        &mut host,
        &json!({"event": {"name": "go", "userMessage": {"@call": "lookup", "args": {"q": "m"}}}}),
    );

    let outcome = host.processor.handle(&answer("a2ui-1", json!(42))).unwrap();

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::InvalidAction);
}

#[test]
fn dispatch_action_null_user_message_sends_no_message_text() {
    let mut host = host();

    let outcome = fire(
        &mut host,
        &json!({"event": {"name": "go", "userMessage": {"@path": "/missing"}}}),
    );

    assert_that!(actions(&outcome)[0].get("userMessage")).is_none();
}

#[test]
fn dispatch_action_past_the_pending_cap_is_a_state_limit_error_and_sends_nothing() {
    let mut host = host();
    host.processor = host
        .processor
        .with_state_limits(StateLimits::default().with_max_pending_calls(1));
    fire(&mut host, &event(json!({"a": lookup("x")})));

    let outcome = fire(&mut host, &event(json!({"a": lookup("y")})));

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].to_string()).contains("limit");
    assert_that!(host.processor.calls.in_flight()).is_equal_to(1);
}

#[test]
fn dispatch_action_parked_run_over_the_cap_ends_its_new_call() {
    let mut host = host();
    host.processor = host
        .processor
        .with_state_limits(StateLimits::default().with_max_pending_calls(2));
    fire(&mut host, &event(json!({"a": lookup("x")})));
    host.processor
        .handle(&crate::processor::host_support::call_message(
            "k1",
            Some("main"),
            crate::processor::host_support::echo(lookup("q")),
        ))
        .unwrap();

    let outcome = fire(&mut host, &event(json!({"a": lookup("y")})));

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
    assert_that!(host.processor.calls.in_flight()).is_equal_to(2);
}

#[test]
fn dispatch_action_call_that_times_out_reports_an_expression_error_and_stops() {
    let mut host = host();
    host.processor = host.processor.with_default_timeout_ms(10);
    fire(
        &mut host,
        &event(json!({"a": lookup("x"), "b": lookup("y")})),
    );
    host.clock.advance(20);

    let outcome = host.processor.expire();
    let late = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(outcome.errors).has_length(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::ExpressionError);
    assert_that!(outcome.errors[0].function_call_id()).is_equal_to(Some("a2ui-1"));
    assert_that!(outcome.outbound).is_empty();
    assert_that!(late.outbound).is_empty();
}

#[test]
fn dispatch_action_dispose_drops_the_run_without_an_answer() {
    let mut host = host();
    fire(&mut host, &event(json!({"a": lookup("x")})));

    let disposed = host.processor.dispose();
    let late = host.processor.handle(&answer("a2ui-1", json!(1))).unwrap();

    assert_that!(disposed.errors).is_empty();
    assert_that!(late.outbound).is_empty();
    assert_that!(late.errors).is_empty();
}

#[test]
fn dispatch_action_without_routing_reports_the_failed_call_and_stops() {
    let mut host = host();
    host.processor = host.processor.with_agent_routing(false);

    let outcome = fire(
        &mut host,
        &event(json!({"a": lookup("x"), "b": lookup("y")})),
    );

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.errors).has_length(1);
}
