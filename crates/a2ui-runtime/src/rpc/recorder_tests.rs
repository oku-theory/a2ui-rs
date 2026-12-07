use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;
use crate::message::RendererMessage;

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
