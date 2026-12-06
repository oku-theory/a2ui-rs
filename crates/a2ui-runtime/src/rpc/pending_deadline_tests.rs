use serde_json::json;
use speculoos::prelude::*;

use super::*;
use crate::evaluate::AgentRequest;

fn request(q: &str) -> AgentRequest {
    AgentRequest {
        catalog_id: "c".into(),
        name: "lookup".into(),
        args: json!({"q": q}).as_object().cloned().unwrap_or_default(),
    }
}

#[test]
fn expired_lists_the_calls_whose_deadline_has_come() {
    let mut calls = PendingCalls::new(10);
    calls.register("a", "s", Some(100)).unwrap();
    calls.register("b", "s", Some(200)).unwrap();
    calls.register("c", "s", None).unwrap();

    assert_that!(calls.expired(99)).is_empty();
    assert_that!(calls.expired(100)).is_equal_to(vec!["a".to_owned()]);
    assert_that!(calls.expired(500)).is_equal_to(vec!["a".to_owned(), "b".to_owned()]);
}

#[test]
fn next_deadline_is_the_earliest_of_the_calls_in_flight() {
    let mut calls = PendingCalls::new(10);
    assert_that!(calls.next_deadline()).is_none();
    calls.register("a", "s", Some(300)).unwrap();
    calls.register("b", "s", Some(200)).unwrap();
    calls.register("c", "s", None).unwrap();

    assert_that!(calls.next_deadline()).is_equal_to(Some(200));

    calls.end("b");
    assert_that!(calls.next_deadline()).is_equal_to(Some(300));
}

#[test]
fn deadline_counts_from_the_time_the_calls_were_told() {
    let mut calls = PendingCalls::new(10).with_default_timeout_ms(Some(50));
    calls.at(1000);

    assert_that!(calls.deadline(None)).is_equal_to(Some(1050));
    assert_that!(calls.deadline(Some(5))).is_equal_to(Some(1005));
    assert_that!(PendingCalls::new(10).deadline(None)).is_none();
}

#[test]
fn routed_calls_take_the_default_timeout() {
    let mut calls = PendingCalls::new(10).with_default_timeout_ms(Some(50));
    calls.at(1000);
    let mut out = Vec::new();

    calls
        .router("s", &mut out)
        .agent_call(request("a"), Mode::Reactive);

    assert_that!(calls.next_deadline()).is_equal_to(Some(1050));
}

#[test]
fn end_frees_the_slot_and_caches_nothing_so_a_binding_asks_again() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    calls
        .router("s", &mut out)
        .agent_call(request("a"), Mode::Reactive);

    let surface = calls.end("a2ui-1");
    calls
        .router("s", &mut out)
        .agent_call(request("a"), Mode::Reactive);

    assert_that!(surface).is_equal_to(Some("s".to_owned()));
    assert_that!(out).has_length(2);
    assert_that!(calls.in_flight()).is_equal_to(1);
}

#[test]
fn end_of_an_unknown_id_is_none() {
    assert_that!(PendingCalls::new(10).end("nope")).is_none();
}

#[test]
fn all_and_on_surface_list_the_calls_in_flight() {
    let mut calls = PendingCalls::new(10);
    calls.register("a", "s", None).unwrap();
    calls.register("b", "t", None).unwrap();

    assert_that!(calls.all()).is_equal_to(vec![
        ("a".to_owned(), "s".to_owned()),
        ("b".to_owned(), "t".to_owned()),
    ]);
    assert_that!(calls.on_surface("t")).is_equal_to(vec!["b".to_owned()]);
}

#[test]
fn disposed_calls_refuse_with_disposed_and_a_router_fails_the_same() {
    let mut calls = PendingCalls::new(10);
    calls.dispose();
    let mut out = Vec::new();

    let routed = calls
        .router("s1", &mut out)
        .agent_call(request("x"), Mode::Imperative);

    assert_that!(calls.unavailable().map(|f| f.code().to_owned()))
        .is_equal_to(Some(CallFailure::DISPOSED.to_owned()));
    assert!(matches!(routed, Routed::Failed { .. }));
    assert_that!(out).is_empty();
}

#[test]
fn unavailable_is_no_listener_without_routing_and_none_when_free() {
    let routing_off = PendingCalls::new(10).with_routing(false);
    let free = PendingCalls::new(10);

    assert_that!(routing_off.unavailable().map(|f| f.code().to_owned()))
        .is_equal_to(Some(CallFailure::NO_LISTENER.to_owned()));
    assert_that!(free.unavailable().is_none()).is_true();
}

#[test]
fn with_max_pending_replaces_the_cap() {
    let mut calls = PendingCalls::new(10).with_max_pending(1);
    calls.register("a", "s1", None).unwrap();

    let error = calls.register("b", "s1", None).unwrap_err();

    assert_that!(error.category()).is_equal_to(crate::Category::Validation);
}

#[test]
fn router_records_the_ids_it_sent_or_shared_as_waits() {
    let mut calls = PendingCalls::new(10);
    let mut out = Vec::new();
    let mut first = calls.router("s1", &mut out);
    first.agent_call(request("x"), Mode::Reactive);
    first.agent_call(request("x"), Mode::Reactive);

    assert_that!(first.into_waits()).is_equal_to(vec!["a2ui-1".to_owned()]);
}

#[test]
fn dispose_forgets_the_shared_calls_and_the_answers_kept() {
    let mut calls = PendingCalls::new(10);
    let key = CallKey::of(&request("x"));
    calls
        .shared
        .insert(("s".to_owned(), key.clone()), "a".to_owned());
    calls.cache.insert(("s".to_owned(), key), (1, Ok(json!(7))));

    calls.dispose();

    assert_that!(calls.shared.is_empty()).is_true();
    assert_that!(calls.cache.is_empty()).is_true();
}
