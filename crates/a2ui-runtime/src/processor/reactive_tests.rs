use serde_json::json;
use speculoos::prelude::*;

use super::{Pass, ScopeSpec};
use crate::processor::host_support::{Host, answer, failure, host, lookup, sent};
use crate::{ErrorCode, Pointer};

/// Asks for `lookup(q)` on `main` as a binding does, on `pass`.
fn ask(host: &mut Host, q: &str, pass: Pass) -> super::Resolved {
    host.processor
        .evaluate_reactive("main", &lookup(q), pass)
        .unwrap()
}

#[test]
fn evaluate_reactive_unanswered_call_is_pending_and_sent_once() {
    let mut host = host();

    let first = ask(&mut host, "x", Pass::First);
    let second = ask(&mut host, "x", Pass::First);

    assert_that!(first.pending).is_true();
    assert_that!(first.value).is_equal_to(json!(null));
    assert_that!(sent(&first.outcome)).has_length(1);
    assert_that!(second.pending).is_true();
    assert_that!(second.outcome.outbound).is_empty();
}

#[test]
fn evaluate_reactive_settled_call_gives_its_value_and_sends_nothing() {
    let mut host = host();
    ask(&mut host, "x", Pass::First);
    host.processor.handle(&answer("a2ui-1", json!(7))).unwrap();

    let again = ask(&mut host, "x", Pass::First);

    assert_that!(again.pending).is_false();
    assert_that!(again.value).is_equal_to(json!(7));
    assert_that!(again.outcome.outbound).is_empty();
}

#[test]
fn evaluate_reactive_failed_call_is_remembered_and_not_reported_on_again() {
    let mut host = host();
    ask(&mut host, "x", Pass::First);
    let failed = host
        .processor
        .handle(&failure("a2ui-1", "EXECUTION_ERROR", "offline"))
        .unwrap();
    assert_that!(failed.errors).has_length(1);

    let again = ask(&mut host, "x", Pass::Again);

    assert_that!(again.value).is_equal_to(json!(null));
    assert_that!(again.outcome.outbound).is_empty();
    assert_that!(again.outcome.errors).is_empty();
}

#[test]
fn evaluate_reactive_failed_call_is_sent_again_on_a_first_pass() {
    let mut host = host();
    ask(&mut host, "x", Pass::First);
    host.processor
        .handle(&failure("a2ui-1", "EXECUTION_ERROR", "offline"))
        .unwrap();

    let first = ask(&mut host, "x", Pass::First);

    assert_that!(first.pending).is_true();
    assert_that!(sent(&first.outcome)).has_length(1);
}

#[test]
fn evaluate_reactive_timed_out_call_is_sent_again_on_every_pass() {
    let mut host = host();
    host.processor = host.processor.with_default_timeout_ms(40);
    ask(&mut host, "x", Pass::First);
    host.clock.advance(40);
    let expired = host.processor.expire();
    assert_that!(expired.settled).has_length(1);

    let again = ask(&mut host, "x", Pass::Again);

    assert_that!(again.pending).is_true();
    assert_that!(sent(&again.outcome)).has_length(1);
}

#[test]
fn evaluate_reactive_unknown_surface_is_an_error() {
    let mut host = host();

    let result = host
        .processor
        .evaluate_reactive("nope", &json!(1), Pass::First);

    let error = result.unwrap_err();
    assert_that!(error.to_string()).contains("Surface not found");
    assert_that!(error.to_string()).contains("nope");
}

#[test]
fn evaluate_reactive_local_error_goes_to_the_outcome() {
    let mut host = host();

    let resolved = host
        .processor
        .evaluate_reactive(
            "main",
            &json!({"@call": "boom", "catalogId": "f"}),
            Pass::First,
        )
        .unwrap();

    assert_that!(resolved.value).is_equal_to(json!(null));
    assert_that!(resolved.outcome.errors).has_length(1);
}

#[test]
fn evaluate_reactive_reports_the_paths_it_read() {
    let mut host = host();

    let resolved = host
        .processor
        .evaluate_reactive(
            "main",
            &json!([{"@path": "/name"}, {"@path": "/n"}]),
            Pass::First,
        )
        .unwrap();

    assert_that!(resolved.value).is_equal_to(json!(["Ada", 3]));
    assert_that!(resolved.reads).is_equal_to(vec![
        Pointer::parse("/n").unwrap(),
        Pointer::parse("/name").unwrap(),
    ]);
}

#[test]
fn evaluate_reactive_reports_the_call_it_waits_for_on_every_pass() {
    let mut host = host();

    let first = ask(&mut host, "x", Pass::First);
    let second = ask(&mut host, "x", Pass::Again);

    assert_that!(first.calls).has_length(1);
    assert_that!(second.calls).is_equal_to(first.calls);
}

#[test]
fn evaluate_scoped_reads_relative_paths_and_index_in_the_item() {
    let mut host = host();
    let item = ScopeSpec {
        base: Pointer::parse("/items/4").unwrap(),
        index: Some(4),
    };
    let value = json!({"i": {"@call": "@index", "args": {"offset": 1}}, "x": {"@path": "x"}});

    let resolved = host
        .processor
        .evaluate_scoped("main", &value, item, Pass::First)
        .unwrap();

    assert_that!(resolved.value).is_equal_to(json!({"i": 5, "x": null}));
    assert_that!(resolved.reads).is_equal_to(vec![
        Pointer::parse("/items/4").unwrap(),
        Pointer::parse("/items/4/x").unwrap(),
    ]);
}

#[test]
fn evaluate_scoped_root_scope_is_evaluate_reactive() {
    let mut host = host();

    let scoped = host
        .processor
        .evaluate_scoped(
            "main",
            &json!({"@path": "/name"}),
            ScopeSpec::root(),
            Pass::First,
        )
        .unwrap();
    let reactive = host
        .processor
        .evaluate_reactive("main", &json!({"@path": "/name"}), Pass::First)
        .unwrap();

    assert_that!(scoped.value).is_equal_to(reactive.value);
    assert_that!(scoped.reads).is_equal_to(reactive.reads);
}

#[test]
fn evaluate_scoped_unknown_surface_is_an_error() {
    let mut host = host();

    let result = host
        .processor
        .evaluate_scoped("nope", &json!(1), ScopeSpec::root(), Pass::First);

    assert_that!(result.unwrap_err().code()).is_equal_to(ErrorCode::IntegrityError);
}
