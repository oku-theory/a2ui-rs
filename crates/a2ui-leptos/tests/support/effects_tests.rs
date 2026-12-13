use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;

fn call(id: &str) -> Value {
    json!({"version": "1.0", "callAgentFunction": {"functionCallId": id}})
}

#[test]
fn resolve_refs_last_call_id_takes_the_last_call_sent() {
    let sent = [
        call("c1"),
        json!({"version": "1.0", "action": {}}),
        call("c2"),
    ];
    let message = json!({"agentFunctionResponse": {"functionCallId": {"$ref": "lastCallId"},
        "list": [{"$ref": "lastCallId"}]}});

    assert_that!(resolve_refs(&message, &sent, "at")).is_equal_to(Ok(json!(
        {"agentFunctionResponse": {"functionCallId": "c2", "list": ["c2"]}})));
}

#[test]
fn resolve_refs_before_any_call_is_an_error() {
    let message = json!({"id": {"$ref": "lastCallId"}});

    assert_that!(resolve_refs(&message, &[], "at")).is_err();
}

#[test]
fn resolve_refs_unknown_reference_is_an_error() {
    let message = json!({"id": {"$ref": "firstCallId"}});

    assert_that!(resolve_refs(&message, &[call("c1")], "at")).is_err();
}

#[test]
fn resolve_refs_ref_with_a_sibling_key_is_an_error() {
    let message = json!({"id": {"$ref": "lastCallId", "x": 1}});

    assert_that!(resolve_refs(&message, &[call("c1")], "at")).is_err();
}

#[test]
fn actions_keeps_only_the_action_payloads_in_order() {
    let sent = [
        json!({"action": {"name": "a"}}),
        call("c"),
        json!({"action": {"name": "b"}}),
    ];

    assert_that!(actions(&sent)).is_equal_to(vec![&json!({"name": "a"}), &json!({"name": "b"})]);
}

#[test]
fn compare_actions_matching_fields_is_empty() {
    let have = json!({"name": "buy", "surfaceId": "s", "context": {"sku": "1"}, "timestamp": "t"});
    let want = [json!({"name": "buy", "surfaceId": "s", "context": {"sku": "1"}})];

    assert_that!(compare_actions(&[&have], &want, "at")).is_empty();
}

#[test]
fn compare_actions_empty_context_stands_for_none() {
    let have = json!({"name": "buy", "context": {}});

    assert_that!(compare_actions(&[&have], &[json!({"name": "buy"})], "at")).is_empty();
}

#[test]
fn compare_actions_unexpected_context_disagrees() {
    let have = json!({"name": "buy", "context": {"sku": "1"}});

    assert_that!(compare_actions(&[&have], &[json!({"name": "buy"})], "at")).has_length(1);
}

#[test]
fn compare_actions_wrong_field_disagrees() {
    let have = json!({"name": "buy", "sourceComponentId": "b"});
    let want = [json!({"name": "buy", "sourceComponentId": "c"})];

    assert_that!(compare_actions(&[&have], &want, "at")).has_length(1);
}

#[test]
fn compare_actions_other_count_disagrees() {
    assert_that!(compare_actions(&[], &[json!({"name": "buy"})], "at")).has_length(1);
}

fn reported(verdict: Option<Result<(), String>>) -> Reported {
    Reported {
        text: "e".to_owned(),
        verdict,
    }
}

#[test]
fn errors_each_judged_ok_is_empty() {
    let found = errors(&[reported(Some(Ok(())))], &[json!({"code": "X"})], "at");

    assert_that!(found).is_empty();
}

#[test]
fn errors_failed_verdict_is_reported() {
    let found = errors(&[reported(Some(Err("no".to_owned())))], &[json!({})], "at");

    assert_that!(found).is_equal_to(vec!["no".to_owned()]);
}

#[test]
fn errors_unjudged_is_reported() {
    assert_that!(errors(&[reported(None)], &[json!({})], "at")).has_length(1);
}

#[test]
fn errors_other_count_disagrees() {
    assert_that!(errors(&[reported(Some(Ok(())))], &[], "at")).has_length(1);
}

#[test]
fn outbound_eq_match_any_takes_any_defined_value() {
    let want = json!({"action": {"timestamp": {"$match": "any"}, "name": "a"}});

    assert_that!(outbound_eq(
        &json!({"action": {"timestamp": "t", "name": "a"}}),
        &want
    ))
    .is_true();
    assert_that!(outbound_eq(
        &json!({"action": {"timestamp": 3, "name": "a"}}),
        &want
    ))
    .is_true();
}

#[test]
fn outbound_eq_match_any_refuses_null_and_absence() {
    let want = json!({"timestamp": {"$match": "any"}});

    assert_that!(outbound_eq(&json!({"timestamp": null}), &want)).is_false();
    assert_that!(outbound_eq(&json!({}), &want)).is_false();
}

#[test]
fn outbound_eq_extra_or_different_field_disagrees() {
    let want = json!({"name": "a"});

    assert_that!(outbound_eq(&json!({"name": "a", "x": 1}), &want)).is_false();
    assert_that!(outbound_eq(&json!({"name": "b"}), &want)).is_false();
    assert_that!(outbound_eq(&json!([{"name": "a"}]), &json!([want]))).is_true();
}

#[test]
fn outbound_eq_numbers_compare_by_value() {
    assert_that!(outbound_eq(&json!(1), &json!(1.0))).is_true();
}

#[test]
fn outbound_eq_object_with_more_than_the_match_key_compares_every_field() {
    let want = json!({"$match": "any", "kind": "a"});

    assert_that!(outbound_eq(&json!({"$match": "any", "kind": "b"}), &want)).is_false();
}
