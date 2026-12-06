use serde_json::{Value, json};
use speculoos::prelude::*;

use super::super::test_support::{Recorder, evaluate, evaluate_routed};
use super::super::{Evaluation, Routed, Scope};
use crate::rpc::CallKey;
use crate::{DataModel, Pointer};

fn p(path: &str) -> Pointer {
    Pointer::parse(path).unwrap()
}

/// `value` evaluated at the root of a surface holding `data`.
fn at_root(value: Value, data: Value) -> Evaluation {
    let data = DataModel::new(data);
    evaluate(&value, &Scope::new("s1", Some("c"), &data))
}

/// `value` evaluated in item `index` of a template over `/items`.
fn in_item(value: Value, index: usize) -> Evaluation {
    let data = DataModel::new(json!({"items": [{"name": "a"}, {"name": "b"}, {"name": "c"}]}));
    let base = p(&format!("/items/{index}"));
    evaluate(
        &value,
        &Scope::new("s1", Some("c"), &data).in_template(base, index),
    )
}

#[test]
fn reads_path_binding_lists_the_path() {
    let evaluation = at_root(json!({"@path": "/user/name"}), json!({}));
    assert_that!(evaluation.reads).is_equal_to(vec![p("/user/name")]);
}

#[test]
fn reads_missing_path_is_still_read() {
    let evaluation = at_root(json!({"@path": "/absent"}), json!({}));
    assert_that!(evaluation.reads).is_equal_to(vec![p("/absent")]);
}

#[test]
fn reads_relative_path_is_resolved_against_the_item() {
    let evaluation = in_item(json!({"@path": "name"}), 1);
    assert_that!(evaluation.reads).is_equal_to(vec![p("/items/1/name")]);
}

#[test]
fn reads_same_path_twice_is_listed_once() {
    let evaluation = at_root(
        json!([{"@path": "/a"}, {"@path": "/b"}, {"@path": "/a"}]),
        json!({}),
    );
    assert_that!(evaluation.reads).is_equal_to(vec![p("/a"), p("/b")]);
}

#[test]
fn reads_literal_is_empty() {
    let evaluation = at_root(json!({"x": [1, "two"]}), json!({}));
    assert_that!(evaluation.reads).is_empty();
}

#[test]
fn reads_format_string_interpolation_lists_each_path() {
    let call = json!({"@call": "fmt", "args": {"value": "${/first} and ${/second}"}});
    let evaluation = at_root(call, json!({"first": 1, "second": 2}));
    assert_that!(evaluation.errors).is_empty();
    assert_that!(evaluation.reads).is_equal_to(vec![p("/first"), p("/second")]);
}

#[test]
fn reads_call_argument_lists_its_path() {
    let call = json!({"@call": "echo", "args": {"value": {"@path": "/a"}}});
    let evaluation = at_root(call, json!({"a": 1}));
    assert_that!(evaluation.reads).is_equal_to(vec![p("/a")]);
}

#[test]
fn reads_index_lists_the_item_base() {
    let evaluation = in_item(json!({"@call": "@index"}), 2);
    assert_that!(evaluation.reads).is_equal_to(vec![p("/items/2")]);
}

#[test]
fn reads_failed_binding_in_a_sibling_keeps_the_others() {
    let value = json!([{"@path": "/a"}, {"@call": "@index"}]);
    let evaluation = at_root(value, json!({}));
    assert_that!(evaluation.errors).has_length(1);
    assert_that!(evaluation.reads).is_equal_to(vec![p("/a")]);
}

#[test]
fn calls_routed_call_lists_its_key() {
    let data = DataModel::new(json!({"q": "x"}));
    let value = json!({"@call": "lookup", "args": {"q": {"@path": "/q"}}});
    let mut router = Recorder::pending();

    let evaluation = evaluate_routed(&value, &Scope::new("s1", Some("c"), &data), &mut router);

    let (request, _) = &router.asked[0];
    assert_that!(evaluation.calls).is_equal_to(vec![CallKey::of(request)]);
    assert_that!(evaluation.reads).is_equal_to(vec![p("/q")]);
}

#[test]
fn calls_same_call_twice_is_listed_once() {
    let data = DataModel::default();
    let call = json!({"@call": "lookup", "args": {"q": "x"}});
    let value = json!([call, call]);
    let mut router = Recorder::pending();

    let evaluation = evaluate_routed(&value, &Scope::new("s1", Some("c"), &data), &mut router);

    assert_that!(evaluation.calls).has_length(1);
}

#[test]
fn calls_local_function_lists_none() {
    let evaluation = at_root(json!({"@call": "site"}), json!({}));
    assert_that!(evaluation.calls).is_empty();
}

#[test]
fn reads_index_offset_binding_lists_the_item_and_the_offset_path() {
    let data = DataModel::new(json!({"items": [1, 2, 3], "o": 1}));
    let value = json!({"@call": "@index", "args": {"offset": {"@path": "/o"}}});
    let scope = Scope::new("s1", Some("c"), &data).in_template(p("/items/1"), 1);

    let evaluation = evaluate(&value, &scope);

    assert_that!(evaluation.errors).is_empty();
    assert_that!(evaluation.reads).is_equal_to(vec![p("/items/1"), p("/o")]);
}

#[test]
fn reads_plain_string_outside_a_call_is_a_literal() {
    let evaluation = at_root(json!({"k": ["${/x}"]}), json!({"x": 1}));
    assert_that!(evaluation.reads).is_empty();
}

#[test]
fn reads_relative_template_part_is_resolved_against_the_item() {
    let evaluation = in_item(json!({"@call": "fmt", "args": {"value": "hi ${name}"}}), 2);
    assert_that!(evaluation.reads).is_equal_to(vec![p("/items/2/name")]);
}

#[test]
fn calls_template_part_never_routes_but_its_reads_count() {
    let data = DataModel::new(json!({"x": 1}));
    let value = json!({"@call": "fmt", "args": {"value": "${/x} ${remote()}"}});
    let mut router = Recorder::pending();

    let evaluation = evaluate_routed(&value, &Scope::new("s1", Some("c"), &data), &mut router);

    assert_that!(evaluation.reads).is_equal_to(vec![p("/x")]);
    assert_that!(evaluation.calls).is_empty();
}

#[test]
fn calls_lists_the_key_when_the_router_answers_a_value() {
    let data = DataModel::default();
    let value = json!({"@call": "lookup", "args": {"q": "x"}});
    let mut router = Recorder::new(|_| Routed::Value(json!(1)));

    let evaluation = evaluate_routed(&value, &Scope::new("s1", Some("c"), &data), &mut router);

    assert_that!(evaluation.value).is_equal_to(json!(1));
    assert_that!(evaluation.calls).has_length(1);
}

#[test]
fn calls_lists_the_key_when_the_router_fails() {
    let data = DataModel::default();
    let value = json!({"@call": "lookup", "args": {"q": "x"}});
    let mut router = Recorder::new(|_| Routed::Failed {
        error: crate::evaluate::not_routed("lookup"),
        reported: false,
    });

    let evaluation = evaluate_routed(&value, &Scope::new("s1", Some("c"), &data), &mut router);

    assert_that!(evaluation.errors).has_length(1);
    assert_that!(evaluation.calls).has_length(1);
}

#[test]
fn calls_omits_a_call_whose_arguments_fail_their_schema() {
    let data = DataModel::default();
    let value = json!({"@call": "lookup", "args": {"n": 1}});
    let mut router = Recorder::pending();

    let evaluation = evaluate_routed(&value, &Scope::new("s1", Some("c"), &data), &mut router);

    assert_that!(evaluation.errors).has_length(1);
    assert_that!(evaluation.calls).is_empty();
}
