use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;
use crate::ErrorCode;

fn request(q: &str) -> AgentRequest {
    AgentRequest {
        catalog_id: "c".into(),
        name: "lookup".into(),
        args: match json!({"q": q}) {
            Value::Object(map) => map,
            other => panic!("not an object: {other}"),
        },
    }
}

/// `calls` asked for `q` on `surface` in `mode`, the messages it sent in `out`.
fn ask(
    calls: &mut PendingCalls,
    surface: &str,
    q: &str,
    mode: Mode,
    out: &mut Vec<RendererMessage>,
) -> Routed {
    calls.router(surface, out).agent_call(request(q), mode)
}

fn ids(out: &[RendererMessage]) -> Vec<String> {
    out.iter()
        .map(|m| {
            m.to_json()["callAgentFunction"]["functionCallId"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

#[test]
fn reactive_first_call_sends_once() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();

    let routed = ask(&mut calls, "s", "a", Mode::Reactive, &mut out);

    assert_that!(matches!(routed, Routed::Pending)).is_true();
    assert_that!(out).has_length(1);
    assert_that!(out[0].to_json()).is_equal_to(json!({
        "version": "1.0",
        "callAgentFunction": {
            "surfaceId": "s",
            "functionCallId": "a2ui-1",
            "callFunction": {"@call": "lookup", "catalogId": "c", "args": {"q": "a"}},
        },
    }));
}

#[test]
fn reactive_shares_in_flight() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);

    let routed = ask(&mut calls, "s", "a", Mode::Reactive, &mut out);

    assert_that!(matches!(routed, Routed::Pending)).is_true();
    assert_that!(out).has_length(1);
    assert_that!(calls.in_flight()).is_equal_to(1);
}

#[test]
fn reactive_other_surface_or_arguments_send_again() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    ask(&mut calls, "t", "a", Mode::Reactive, &mut out);
    ask(&mut calls, "s", "b", Mode::Reactive, &mut out);

    assert_that!(ids(&out)).is_equal_to(vec![
        "a2ui-1".to_owned(),
        "a2ui-2".into(),
        "a2ui-3".into(),
    ]);
}

#[test]
fn reactive_settled_value_is_cached() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);

    let surface = calls.settle("a2ui-1", Ok(json!(7)));
    let routed = ask(&mut calls, "s", "a", Mode::Reactive, &mut out);

    assert_that!(surface).is_equal_to(Some("s".to_owned()));
    assert_that!(matches!(routed, Routed::Value(v) if v == json!(7))).is_true();
    assert_that!(out).has_length(1);
    assert_that!(calls.in_flight()).is_equal_to(0);
}

#[test]
fn reactive_settled_failure_is_cached_and_never_reported_again() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    calls.settle(
        "a2ui-1",
        Err(CallFailure::new("NOT_FOUND", "no such record")),
    );

    let routed = ask(&mut calls, "s", "a", Mode::Reactive, &mut out);

    let Routed::Failed { error, reported } = routed else {
        panic!("expected a failure");
    };
    assert_that!(reported).is_true();
    assert_that!(error.to_string())
        .is_equal_to("Call to the agent failed (NOT_FOUND): no such record".to_owned());
    assert_that!(out).has_length(1);
}

#[test]
fn imperative_never_shares_or_caches() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Imperative, &mut out);
    ask(&mut calls, "s", "a", Mode::Imperative, &mut out);
    calls.settle("a2ui-1", Ok(json!(1)));
    calls.settle("a2ui-2", Ok(json!(1)));

    let routed = ask(&mut calls, "s", "a", Mode::Imperative, &mut out);

    assert_that!(matches!(routed, Routed::Pending)).is_true();
    assert_that!(ids(&out)).has_length(3);
}

#[test]
fn imperative_does_not_read_a_reactive_cache() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    calls.settle("a2ui-1", Ok(json!(1)));

    ask(&mut calls, "s", "a", Mode::Imperative, &mut out);

    assert_that!(out).has_length(2);
}

#[test]
fn forget_surface_drops_its_calls_and_answers_and_keeps_the_others() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    calls.settle("a2ui-1", Ok(json!(1)));
    ask(&mut calls, "s", "b", Mode::Reactive, &mut out);
    ask(&mut calls, "t", "b", Mode::Reactive, &mut out);
    ask(&mut calls, "t", "c", Mode::Reactive, &mut out);
    calls.settle("a2ui-4", Ok(json!(2)));

    let ended = calls.forget_surface("s");

    assert_that!(ended).is_equal_to(vec!["a2ui-2".to_owned()]);
    assert_that!(
        calls
            .shared
            .keys()
            .map(|(s, _)| s.as_str())
            .collect::<Vec<_>>()
    )
    .is_equal_to(vec!["t"]);
    assert_that!(
        calls
            .cache
            .keys()
            .map(|(s, _)| s.as_str())
            .collect::<Vec<_>>()
    )
    .is_equal_to(vec!["t"]);
    assert_that!(calls.in_flight()).is_equal_to(1);
    assert_that!(calls.settle("a2ui-2", Ok(json!(1)))).is_none();
}

#[test]
fn forget_surface_makes_its_binding_ask_again() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    calls.settle("a2ui-1", Ok(json!(1)));

    calls.forget_surface("s");
    let again = ask(&mut calls, "s", "a", Mode::Reactive, &mut out);

    assert_that!(matches!(again, Routed::Pending)).is_true();
    assert_that!(out).has_length(2);
}

#[test]
fn settle_unknown_id_is_none() {
    let mut calls = PendingCalls::new(10);

    assert_that!(calls.settle("a2ui-9", Ok(Value::Null))).is_none();
}

#[test]
fn settle_past_the_cap_evicts_the_answer_that_settled_first() {
    let mut calls = PendingCalls::new(2);
    let mut out = Vec::new();
    for q in ["c", "a", "b"] {
        ask(&mut calls, "s", q, Mode::Reactive, &mut out);
        let id = ids(&out).pop().unwrap_or_default();
        calls.settle(&id, Ok(json!(q)));
    }
    let sent = out.len();

    let a = ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    let b = ask(&mut calls, "s", "b", Mode::Reactive, &mut out);
    let c = ask(&mut calls, "s", "c", Mode::Reactive, &mut out);

    assert_that!(matches!(a, Routed::Value(_))).is_true();
    assert_that!(matches!(b, Routed::Value(_))).is_true();
    assert_that!(matches!(c, Routed::Pending)).is_true();
    assert_that!(out.len()).is_equal_to(sent + 1);
}

#[test]
fn settle_an_answer_already_cached_evicts_nothing() {
    let mut calls = PendingCalls::new(2);
    let mut out = Vec::new();
    for q in ["a", "b"] {
        ask(&mut calls, "s", q, Mode::Reactive, &mut out);
        let id = ids(&out).pop().unwrap_or_default();
        calls.settle(&id, Ok(json!(q)));
    }
    calls
        .cache
        .remove(&("s".to_owned(), CallKey::of(&request("a"))));
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    calls.settle("a2ui-3", Ok(json!("a")));

    let b = ask(&mut calls, "s", "b", Mode::Reactive, &mut out);

    assert_that!(matches!(b, Routed::Value(_))).is_true();
    assert_that!(calls.cache.len()).is_equal_to(2);
}

#[test]
fn cached_answer_is_served_at_the_cap() {
    let mut calls = PendingCalls::new(1);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    calls.settle("a2ui-1", Ok(json!(1)));
    ask(&mut calls, "s", "b", Mode::Reactive, &mut out);

    let cached = ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    let shared = ask(&mut calls, "s", "b", Mode::Reactive, &mut out);

    assert_that!(matches!(cached, Routed::Value(_))).is_true();
    assert_that!(matches!(shared, Routed::Pending)).is_true();
    assert_that!(out).has_length(2);
}

#[test]
fn imperative_past_max_pending_is_a_failed_route() {
    let mut calls = PendingCalls::new(1);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Imperative, &mut out);

    let routed = ask(&mut calls, "s", "a", Mode::Imperative, &mut out);

    assert_that!(matches!(
        routed,
        Routed::Failed {
            reported: false,
            ..
        }
    ))
    .is_true();
    assert_that!(out).has_length(1);
}

#[test]
fn reactive_asks_again_after_an_imperative_call_settles() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Imperative, &mut out);
    calls.settle("a2ui-1", Ok(json!(1)));

    let routed = ask(&mut calls, "s", "a", Mode::Reactive, &mut out);

    assert_that!(matches!(routed, Routed::Pending)).is_true();
    assert_that!(out).has_length(2);
}

#[test]
fn reactive_does_not_share_an_imperative_call_in_flight() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Imperative, &mut out);

    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);

    assert_that!(out).has_length(2);
}

#[test]
fn ids_are_a_counter_with_prefix() {
    let mut calls = PendingCalls::new(10).with_prefix("host.1_x-y").unwrap();
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Imperative, &mut out);
    ask(&mut calls, "s", "a", Mode::Imperative, &mut out);

    assert_that!(ids(&out)).is_equal_to(vec!["host.1_x-y-1".to_owned(), "host.1_x-y-2".into()]);
}

#[rstest]
#[case::empty("")]
#[case::too_long(&"a".repeat(33))]
#[case::space("a b")]
#[case::slash("a/b")]
#[case::non_ascii("é")]
fn with_prefix_invalid_is_a_validation_error(#[case] prefix: &str) {
    let error = PendingCalls::new(1).with_prefix(prefix).unwrap_err();

    assert_that!(error.code()).is_equal_to(ErrorCode::ValidationFailed);
}

#[test]
fn with_prefix_longest_is_accepted() {
    assert_that!(PendingCalls::new(1).with_prefix(&"a".repeat(32))).is_ok();
}

#[test]
fn ids_skip_one_a_host_call_holds() {
    let mut calls = PendingCalls::new(10);
    calls.register("a2ui-1", "s", None).unwrap();
    let mut out = Vec::new();

    ask(&mut calls, "s", "a", Mode::Imperative, &mut out);

    assert_that!(ids(&out)).is_equal_to(vec!["a2ui-2".to_owned()]);
}

#[test]
fn holds_tells_whether_a_call_in_flight_has_the_id() {
    let mut calls = PendingCalls::new(10);
    calls.register("x", "s", None).unwrap();

    assert_that!(calls.holds("x")).is_true();
    assert_that!(calls.holds("y")).is_false();
}

#[test]
fn limit_past_max_pending_is_a_failed_route() {
    let mut calls = PendingCalls::new(1);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);

    let routed = ask(&mut calls, "s", "b", Mode::Reactive, &mut out);

    let Routed::Failed { error, reported } = routed else {
        panic!("expected a failure");
    };
    assert_that!(reported).is_false();
    assert_that!(error.to_string()).is_equal_to("pending calls limit of 1 exceeded".to_owned());
    assert_that!(out).has_length(1);
}

#[test]
fn register_past_a_non_empty_cap_is_a_limit_error() {
    let mut calls = PendingCalls::new(1);
    calls.register("x", "s", None).unwrap();

    let error = calls.register("y", "s", None).unwrap_err();

    assert_that!(error.to_string()).is_equal_to("pending calls limit of 1 exceeded".to_owned());
}

#[test]
fn register_past_max_pending_is_a_limit_error() {
    let mut calls = PendingCalls::new(0);

    let error = calls.register("x", "s", None).unwrap_err();

    assert_that!(error.to_string()).is_equal_to("pending calls limit of 0 exceeded".to_owned());
}

#[rstest]
#[case::reactive(Mode::Reactive)]
#[case::imperative(Mode::Imperative)]
fn without_routing_every_call_fails_with_no_listener(#[case] mode: Mode) {
    let mut calls = PendingCalls::new(10).with_routing(false);
    let mut out = Vec::new();

    let routed = ask(&mut calls, "s", "a", mode, &mut out);

    let Routed::Failed { error, reported } = routed else {
        panic!("expected a failure");
    };
    assert_that!(reported).is_false();
    assert_that!(error.to_string()).is_equal_to(
        "Call to the agent failed (NO_LISTENER): No agent to send to for function 'lookup'"
            .to_owned(),
    );
    assert_that!(out).is_empty();
}

/// `calls`' recorder for surface `s` asking for `q`.
fn record(recorder: &mut Recorder<'_>, q: &str) -> Routed {
    recorder.agent_call(request(q), Mode::Reactive)
}

#[test]
fn recorder_records_a_new_call_once_and_changes_nothing() {
    let calls = PendingCalls::new(10);
    let mut recorder = calls.recorder("s");

    let first = record(&mut recorder, "a");
    let again = record(&mut recorder, "a");

    assert_that!(matches!(first, Routed::Pending)).is_true();
    assert_that!(matches!(again, Routed::Pending)).is_true();
    assert_that!(recorder.into_wanted()).has_length(1);
    assert_that!(calls.in_flight()).is_equal_to(0);
}

#[test]
fn recorder_joins_a_call_in_flight() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    let mut recorder = calls.recorder("s");

    let routed = record(&mut recorder, "a");

    assert_that!(matches!(routed, Routed::Pending)).is_true();
    assert_that!(recorder.into_wanted()).is_empty();
}

#[test]
fn recorder_answers_from_a_cached_value() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    calls.settle("a2ui-1", Ok(json!(7)));
    let mut recorder = calls.recorder("s");

    let routed = record(&mut recorder, "a");

    assert_that!(matches!(routed, Routed::Value(v) if v == json!(7))).is_true();
    assert_that!(recorder.into_wanted()).is_empty();
}

#[test]
fn recorder_treats_a_cached_failure_as_a_call_to_send_again() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    calls.settle("a2ui-1", Err(CallFailure::new("NOT_FOUND", "no record")));
    let mut recorder = calls.recorder("s");

    let routed = record(&mut recorder, "a");
    let wanted = recorder.into_wanted();
    calls.send("s", wanted, &mut out);

    assert_that!(matches!(routed, Routed::Pending)).is_true();
    assert_that!(ids(&out)).is_equal_to(vec!["a2ui-1".to_owned(), "a2ui-2".into()]);
}

#[test]
fn recorder_keeping_failures_answers_a_cached_failure_without_a_new_call() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    calls.settle("a2ui-1", Err(CallFailure::new("NOT_FOUND", "no record")));
    let mut recorder = calls.recorder("s").keeping_failures();

    let routed = record(&mut recorder, "a");

    assert_that!(matches!(routed, Routed::Failed { reported: true, .. })).is_true();
    assert_that!(recorder.into_wanted()).is_empty();
}

#[test]
fn recorder_counts_calls_in_flight_and_recorded_against_the_cap() {
    let mut calls = PendingCalls::new(2);
    let mut out = Vec::new();
    ask(&mut calls, "s", "a", Mode::Reactive, &mut out);
    let mut recorder = calls.recorder("s");

    let within = record(&mut recorder, "b");
    let over = record(&mut recorder, "c");

    assert_that!(matches!(within, Routed::Pending)).is_true();
    let Routed::Failed { error, reported } = over else {
        panic!("expected the cap to refuse");
    };
    assert_that!(reported).is_false();
    assert_that!(error.to_string()).is_equal_to("pending calls limit of 2 exceeded".to_owned());
    assert_that!(recorder.into_wanted()).has_length(1);
}

#[rstest]
#[case::disposed(true, "DISPOSED")]
#[case::no_listener(false, "NO_LISTENER")]
fn recorder_refuses_when_no_call_can_be_sent(#[case] disposed: bool, #[case] code: &str) {
    let mut calls = PendingCalls::new(10).with_routing(disposed);
    if disposed {
        calls.dispose();
    }
    let mut recorder = calls.recorder("s");

    let routed = record(&mut recorder, "a");

    let Routed::Failed { error, reported } = routed else {
        panic!("expected a failure");
    };
    assert_that!(reported).is_false();
    assert_that!(error.to_string()).contains(code);
    assert_that!(error.to_string()).contains("lookup");
    assert_that!(recorder.into_wanted()).is_empty();
}

#[test]
fn send_sends_what_the_recorder_recorded() {
    let mut calls = PendingCalls::new(10);
    let mut recorder = calls.recorder("s");
    record(&mut recorder, "a");
    record(&mut recorder, "b");
    let wanted = recorder.into_wanted();
    let mut out = Vec::new();

    calls.send("s", wanted, &mut out);

    assert_that!(ids(&out)).is_equal_to(vec!["a2ui-1".to_owned(), "a2ui-2".into()]);
    assert_that!(calls.in_flight()).is_equal_to(2);
}
