//! What a failed batch leaves unsent is delivered by the next `Ok` call of any kind.

use super::*;
use crate::processor::host_support::sent;
use crate::{ActionScope, Gesture, NodeId};

/// A processor after a batch that created `s` and then failed: the `ask` call of `s` is carried.
///
/// Gives the processor, the `Text` reading `/n` and the `Button` firing an event.
fn failed_batch() -> (MessageProcessor, NodeId, NodeId) {
    let mut processor = processor(true);
    let batch = json!([
        {"version": V, "createSurface": {"surfaceId": "s", "catalogId": "t", "components": [
            {"id": "root", "component": "Column", "children": ["t", "b", "w"]},
            {"id": "t", "component": "Text", "text": {"@path": "/n"}},
            {"id": "b", "component": "Button", "action": {"event": {"name": "go"}}},
            {"id": "w", "component": "Text", "text": ask()}]}},
        {"version": V}
    ]);
    processor.handle_batch(&batch).unwrap_err();
    let kids = match root_of(&processor).prop("children") {
        Some(Prop::Nodes(ids)) => ids.clone(),
        other => panic!("no children: {other:?}"),
    };
    (processor, kids[0], kids[1])
}

/// How many of the `ask` calls of the failed batch `outcome` sends.
fn carried_asks(outcome: &Outcome) -> usize {
    sent(outcome)
        .iter()
        .filter(|message| message.to_string().contains("\"ask\""))
        .count()
}

/// Asserts `outcome` delivered the carried call, and that the next outcome does not.
fn assert_delivered_once(processor: &mut MessageProcessor, outcome: &Outcome) {
    assert_that!(carried_asks(outcome)).is_equal_to(1);
    let next = processor.handle(&set("/n", json!(9))).unwrap();
    assert_that!(carried_asks(&next)).is_equal_to(0);
}

#[test]
fn handle_batch_delivers_the_carried_outcome() {
    let (mut processor, ..) = failed_batch();
    let outcome = processor
        .handle_batch(&json!([{"version": V, "updateDataModel": {"surfaceId": "s", "path": "/n", "value": 1}}]))
        .unwrap();
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn write_delivers_the_carried_outcome() {
    let (mut processor, text, _) = failed_batch();
    let outcome = processor.write("s", text, "text", json!(1)).unwrap();
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn invoke_delivers_the_carried_outcome() {
    let (mut processor, _, button) = failed_batch();
    let outcome = processor.invoke("s", button, "action", None).unwrap();
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn dispatch_action_delivers_the_carried_outcome() {
    let (mut processor, ..) = failed_batch();
    let action = json!({"event": {"name": "go"}});
    let outcome = processor
        .dispatch_action("s", "b", &action, ActionScope::default(), Gesture::user())
        .unwrap();
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn gesture_delivers_the_carried_outcome() {
    let (mut processor, ..) = failed_batch();
    let action = json!({"event": {"name": "go"}});
    let outcome = processor
        .gesture("s", "b", &action, ActionScope::default())
        .unwrap();
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn call_agent_delivers_the_carried_outcome() {
    let (mut processor, ..) = failed_batch();
    let call = json!({"call": "other"});
    let outcome = processor
        .call_agent("s", "mine", call.as_object().unwrap(), None)
        .unwrap();
    assert_that!(outcome.outbound.len()).is_equal_to(2);
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn remove_component_delivers_the_carried_outcome() {
    let (mut processor, ..) = failed_batch();
    let outcome = processor.remove_component("s", "t").unwrap();
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn cancel_surface_calls_delivers_the_carried_outcome() {
    let (mut processor, ..) = failed_batch();
    let outcome = processor.cancel_surface_calls("s");
    assert_that!(outcome.settled.len()).is_equal_to(1);
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn expire_delivers_the_carried_outcome() {
    let (mut processor, ..) = failed_batch();
    let outcome = processor.expire();
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn dispose_delivers_the_carried_outcome() {
    let (mut processor, ..) = failed_batch();
    let outcome = processor.dispose();
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn dispose_surface_delivers_the_carried_outcome() {
    let (mut processor, ..) = failed_batch();
    let outcome = processor.dispose_surface("s");
    assert_delivered_once(&mut processor, &outcome);
}

#[test]
fn failed_call_keeps_the_carried_outcome() {
    let (mut processor, text, _) = failed_batch();
    processor.write("s", text, "nope", json!(1)).unwrap_err();
    processor.remove_component("s", "missing").unwrap_err();
    processor.invoke("s", text, "text", None).unwrap_err();

    let outcome = processor.handle(&set("/n", json!(1))).unwrap();

    assert_that!(carried_asks(&outcome)).is_equal_to(1);
}

#[test]
fn delete_surface_inside_a_batch_does_not_deliver_the_carried_outcome_midway() {
    let (mut processor, ..) = failed_batch();
    let batch = json!([{"version": V, "deleteSurface": {"surfaceId": "s"}}]);
    let outcome = processor.handle_batch(&batch).unwrap();
    assert_that!(carried_asks(&outcome)).is_equal_to(1);
    assert_that!(outcome.settled.len()).is_equal_to(1);
}
