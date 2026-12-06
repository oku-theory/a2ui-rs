use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::{Tracked, actions, outbound, values};
use crate::handlers::routing::Effects;

/// Effects that sent `calls`.
fn sent(calls: Vec<Value>) -> Effects {
    Effects {
        outbound: calls,
        ..Effects::default()
    }
}

/// Effects that dispatched `actions`.
fn dispatched(actions: Vec<Value>) -> Effects {
    Effects {
        actions,
        ..Effects::default()
    }
}

#[rstest]
#[case::too_few(vec![json!(1)], vec![json!(1), json!(2)], false)]
#[case::too_many(vec![json!(1), json!(2)], vec![json!(1)], false)]
#[case::swapped_in_order(vec![json!(1), json!(2)], vec![json!(2), json!(1)], false)]
#[case::duplicate_expected_once_sent(vec![json!(1), json!(2)], vec![json!(1), json!(1)], true)]
#[case::duplicate_sent_once_expected(vec![json!(1), json!(1)], vec![json!(1), json!(2)], true)]
fn outbound_calls_differing_from_the_expected_ones_fail(
    #[case] have: Vec<Value>,
    #[case] want: Vec<Value>,
    #[case] any_order: bool,
) {
    let error = outbound(&sent(have), &want, any_order, "at").unwrap_err();

    assert_that!(error).contains("expected");
}

#[test]
fn outbound_calls_swapped_are_accepted_in_any_order() {
    let effects = sent(vec![json!(1), json!(2)]);

    assert_that!(outbound(&effects, &[json!(2), json!(1)], true, "at")).is_ok();
}

#[test]
fn actions_count_mismatch_fails_naming_the_dispatched_ones() {
    let effects = dispatched(vec![json!({"name": "a"})]);

    let error = actions(&effects, &[], "at").unwrap_err();

    assert_that!(error).contains("dispatched");
}

#[test]
fn actions_user_message_sent_but_not_expected_fails() {
    let effects = dispatched(vec![json!({"name": "a", "userMessage": "hi"})]);

    let error = actions(&effects, &[json!({"name": "a"})], "at").unwrap_err();

    assert_that!(error).contains("userMessage");
}

#[test]
fn actions_user_message_expected_but_not_sent_fails() {
    let effects = dispatched(vec![json!({"name": "a"})]);

    let error = actions(&effects, &[json!({"name": "a", "userMessage": "hi"})], "at").unwrap_err();

    assert_that!(error).contains("userMessage");
}

#[test]
fn actions_empty_context_sent_but_not_expected_is_accepted() {
    let effects = dispatched(vec![json!({"name": "a", "context": {}})]);

    assert_that!(actions(&effects, &[json!({"name": "a"})], "at")).is_ok();
}

#[test]
fn values_count_mismatch_fails_naming_the_values() {
    let tracked = [Tracked::new(json!(1), false)];

    let error = values(&tracked, &[json!(null), json!(null)], "at").unwrap_err();

    assert_that!(error).contains("values are");
}

#[test]
fn values_differing_value_fails() {
    let tracked = [Tracked::new(json!(1), false)];

    let error = values(&tracked, &[json!(2)], "at").unwrap_err();

    assert_that!(error).contains("expected");
}
