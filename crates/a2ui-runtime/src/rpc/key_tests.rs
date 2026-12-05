use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;

fn request(args: Value) -> AgentRequest {
    AgentRequest {
        catalog_id: "c".into(),
        name: "f".into(),
        args: args.as_object().cloned().unwrap_or_default(),
    }
}

#[test]
fn canonical_sorts_keys_recursively() {
    let text = canonical(&json!({"b": [{"z": 1, "a": 2}], "a": "x"}));

    assert_that!(text).is_equal_to(r#"{"a":"x","b":[{"a":2,"z":1}]}"#.to_owned());
}

#[rstest]
#[case::float_zero(json!(0.0), "0")]
#[case::negative_zero(json!(-0.0), "0")]
#[case::integer(json!(-3), "-3")]
#[case::fraction(json!(1.5), "1.5")]
#[case::text_escaped(json!("a\"b\n"), r#""a\"b\n""#)]
#[case::scalars(json!([true, null, false]), "[true,null,false]")]
#[case::empty(json!({"a": [], "b": {}}), r#"{"a":[],"b":{}}"#)]
fn canonical_scalar_prints_one_way(#[case] value: Value, #[case] expected: &str) {
    assert_that!(canonical(&value)).is_equal_to(expected.to_owned());
}

#[test]
fn canonical_deep_nesting_does_not_overflow_the_stack() {
    let mut value = json!(1);
    for _ in 0..200_000 {
        value = Value::Array(vec![value]);
    }

    let text = canonical(&value);

    assert_that!(text.len()).is_equal_to(400_001);
    // Dropping a 200 000-deep value recurses in serde_json; leak it as the fuzz targets do.
    std::mem::forget(value);
}

#[test]
fn key_equal_for_reordered_arguments() {
    let first = CallKey::of(&request(json!({"a": 1, "b": {"x": 1, "y": 2}})));
    let second = CallKey::of(&request(json!({"b": {"y": 2, "x": 1}, "a": 1})));

    assert_that!(first).is_equal_to(second);
}

#[rstest]
#[case::argument(json!({"a": 2}))]
#[case::more_arguments(json!({"a": 1, "b": 1}))]
fn key_differs_for_other_arguments(#[case] other: Value) {
    let key = CallKey::of(&request(json!({"a": 1})));

    assert_that!(key).is_not_equal_to(CallKey::of(&request(other)));
}

#[test]
fn key_differs_for_another_catalog_or_name() {
    let key = CallKey::of(&request(json!({})));
    let mut other = request(json!({}));
    other.catalog_id = "d".into();
    let mut renamed = request(json!({}));
    renamed.name = "g".into();

    assert_that!(key.clone()).is_not_equal_to(CallKey::of(&other));
    assert_that!(key).is_not_equal_to(CallKey::of(&renamed));
}
