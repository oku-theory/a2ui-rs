use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::super::test_support::{load, v10};
use super::compiles;
use crate::function::Args;
use crate::{Catalog, Category};

fn args(value: Value) -> Args {
    value.as_object().unwrap().clone()
}

fn catalog() -> Catalog {
    load(v10(json!({
        "functions": {
            "quote": {
                "type": "object",
                "returnType": "number",
                "properties": {
                    "@call": {"const": "quote"},
                    "args": {
                        "type": "object",
                        "properties": {
                            "symbol": {"type": "string"},
                            "currency": {"type": "string", "default": "USD"},
                            "options": {
                                "type": "object",
                                "properties": {
                                    "extendedHours": {"type": "boolean", "default": false}
                                },
                                "additionalProperties": false
                            }
                        },
                        "required": ["symbol"],
                        "additionalProperties": false
                    }
                },
                "required": ["@call", "args"]
            },
            "open": {
                "type": "object",
                "returnType": "string",
                "properties": {
                    "@call": {"const": "open"},
                    "args": {"type": "object", "properties": {"value": {"type": "string"}}}
                }
            },
            "bare": {"type": "object", "returnType": "string"}
        }
    })))
    .unwrap()
}

fn validated(function: &str, input: Value) -> Result<Args, crate::Error> {
    catalog()
        .function(function)
        .unwrap()
        .validate_args(&args(input))
}

#[test]
fn validate_args_accepts_conforming_args() {
    let input = json!({"symbol": "GOOG", "currency": "EUR"});

    let result = validated("quote", input.clone());

    assert_that!(result.unwrap()).is_equal_to(args(input));
}

#[test]
fn validate_args_rejects_wrong_type_naming_the_property() {
    let err = validated("quote", json!({"symbol": 7})).unwrap_err();

    assert_that!(err.category()).is_equal_to(Category::Validation);
    assert_that!(err.to_string()).contains("at '/symbol'");
}

#[test]
fn validate_args_rejects_missing_required() {
    let err = validated("quote", json!({})).unwrap_err();

    assert_that!(err.category()).is_equal_to(Category::Validation);
    assert_that!(err.to_string()).contains("\"symbol\" is a required property");
}

#[test]
fn validate_args_rejects_additional_property_when_closed() {
    let err = validated("quote", json!({"symbol": "GOOG", "extra": 1})).unwrap_err();

    assert_that!(err.category()).is_equal_to(Category::Validation);
    assert_that!(err.to_string()).contains("'extra'");
}

#[test]
fn validate_args_applies_top_level_default() {
    let result = validated("quote", json!({"symbol": "GOOG"})).unwrap();

    assert_that!(result).is_equal_to(args(json!({"symbol": "GOOG", "currency": "USD"})));
}

#[test]
fn validate_args_keeps_an_explicit_value_over_its_default() {
    let result = validated("quote", json!({"symbol": "GOOG", "currency": "EUR"})).unwrap();

    assert_that!(result.get("currency")).is_equal_to(Some(&json!("EUR")));
}

#[test]
fn validate_args_applies_nested_default() {
    let result = validated("quote", json!({"symbol": "GOOG", "options": {}})).unwrap();

    assert_that!(result.get("options")).is_equal_to(Some(&json!({"extendedHours": false})));
}

#[test]
fn validate_args_does_not_invent_a_parent_without_a_default() {
    let result = validated("quote", json!({"symbol": "GOOG"})).unwrap();

    assert_that!(result.get("options")).is_none();
}

fn nested(property: Value, defs: Value) -> Catalog {
    load(v10(json!({"$defs": defs, "functions": {"f": {
        "type": "object",
        "returnType": "string",
        "properties": {
            "@call": {"const": "f"},
            "args": {"type": "object", "properties": {"p": property}}
        }
    }}})))
    .unwrap()
}

#[rstest]
#[case::properties(
    json!({"type": "object", "properties": {"a": {"default": 1}}}),
    json!({}), json!({"p": {}}), json!({"p": {"a": 1}}))]
#[case::items(
    json!({"type": "array", "items": {"type": "object", "properties": {"a": {"default": 1}}}}),
    json!({}), json!({"p": [{}, {"a": 2}]}), json!({"p": [{"a": 1}, {"a": 2}]}))]
#[case::prefix_items(
    json!({"type": "array", "prefixItems": [
        {"type": "object", "properties": {"a": {"default": 1}}},
        {"type": "object", "properties": {"b": {"default": 2}}}]}),
    json!({}), json!({"p": [{}, {}, {}]}), json!({"p": [{"a": 1}, {"b": 2}, {}]}))]
#[case::all_of(
    json!({"allOf": [
        {"type": "object", "properties": {"a": {"default": 1}}},
        {"properties": {"b": {"default": 2}}}]}),
    json!({}), json!({"p": {}}), json!({"p": {"a": 1, "b": 2}}))]
#[case::reference(
    json!({"$ref": "#/$defs/Opts"}),
    json!({"Opts": {"type": "object", "properties": {"a": {"default": 1}}}}),
    json!({"p": {}}), json!({"p": {"a": 1}}))]
#[case::reference_to_a_default(
    json!({"type": "object", "properties": {"a": {"$ref": "#/$defs/One"}}}),
    json!({"One": {"type": "number", "default": 1}}),
    json!({"p": {}}), json!({"p": {"a": 1}}))]
#[case::items_through_a_reference(
    json!({"$ref": "#/$defs/List"}),
    json!({"List": {"type": "array", "items": {"type": "object", "properties": {"a": {"default": 1}}}}}),
    json!({"p": [{}]}), json!({"p": [{"a": 1}]}))]
#[case::items_through_all_of(
    json!({"allOf": [{"type": "array"},
        {"items": {"type": "object", "properties": {"a": {"default": 1}}}},
        {"items": {"type": "object", "properties": {"b": {"default": 2}}}}]}),
    json!({}), json!({"p": [{}]}), json!({"p": [{"a": 1, "b": 2}]}))]
#[case::prefix_falls_through_to_items(
    json!({"type": "array",
        "prefixItems": [{"type": "object", "properties": {"a": {"default": 1}}}],
        "items": {"type": "object", "properties": {"b": {"default": 2}}}}),
    json!({}), json!({"p": [{}, {}]}), json!({"p": [{"a": 1}, {"b": 2}]}))]
#[case::array_of_arrays_of_objects(
    json!({"type": "array", "items": {"type": "array", "items": {
        "type": "object", "properties": {"a": {"default": 1}}}}}),
    json!({}), json!({"p": [[{}], [{}, {"a": 3}]]}), json!({"p": [[{"a": 1}], [{"a": 1}, {"a": 3}]]}))]
#[case::array_inside_an_object_inside_an_array(
    json!({"type": "array", "items": {"type": "object", "properties": {
        "q": {"type": "array", "items": {"type": "object", "properties": {"a": {"default": 1}}}}}}}),
    json!({}), json!({"p": [{"q": [{}]}]}), json!({"p": [{"q": [{"a": 1}]}]}))]
#[case::boolean_items_ignored(
    json!({"type": "array", "items": false}),
    json!({}), json!({"p": []}), json!({"p": []}))]
#[case::all_of_with_a_reference_to_a_nested_reference(
    json!({"allOf": [{"$ref": "#/$defs/Opts"}]}),
    json!({"Opts": {"type": "object", "properties": {"a": {"$ref": "#/$defs/One"}}}, "One": {"default": 1}}),
    json!({"p": {}}), json!({"p": {"a": 1}}))]
#[case::explicit_null_kept(
    json!({"type": "object", "properties": {"a": {"default": 1}}}),
    json!({}), json!({"p": {"a": null}}), json!({"p": {"a": null}}))]
#[case::first_all_of_default_wins(
    json!({"allOf": [
        {"properties": {"a": {"default": 1}}},
        {"properties": {"a": {"default": 2}}}]}),
    json!({}), json!({"p": {}}), json!({"p": {"a": 1}}))]
#[case::default_object_is_filled_in_turn(
    json!({"type": "object", "default": {}, "properties": {"a": {"default": 1}}}),
    json!({}), json!({}), json!({"p": {"a": 1}}))]
#[case::no_invented_parent(
    json!({"type": "object", "properties": {"a": {"default": 1}}}),
    json!({}), json!({}), json!({}))]
#[case::explicit_value_kept(
    json!({"type": "object", "properties": {"a": {"default": 1}}}),
    json!({}), json!({"p": {"a": 5}}), json!({"p": {"a": 5}}))]
#[case::non_object_left_to_the_schema_check(
    json!({"properties": {"a": {"default": 1}}}),
    json!({}), json!({"p": 3}), json!({"p": 3}))]
fn validate_args_applies_defaults_at_every_depth(
    #[case] property: Value,
    #[case] defs: Value,
    #[case] input: Value,
    #[case] expected: Value,
) {
    let catalog = nested(property, defs);

    let result = catalog.function("f").unwrap().validate_args(&args(input));

    assert_that!(result.unwrap()).is_equal_to(args(expected));
}

#[test]
fn validate_args_rejects_an_invalid_nested_default() {
    let catalog = nested(
        json!({"type": "object", "properties": {"a": {"type": "string", "default": 1}}}),
        json!({}),
    );

    let result = catalog
        .function("f")
        .unwrap()
        .validate_args(&args(json!({"p": {}})));

    assert_that!(result).is_err();
}

#[rstest]
#[case::reference_default(json!({"a": {"$ref": "#/$defs/One"}}), json!({"One": {"default": 1}}), None)]
#[case::no_default(json!({"a": {"type": "number"}}), json!({}), Some("a"))]
fn missing_argument_counts_a_default_behind_a_reference(
    #[case] properties: Value,
    #[case] defs: Value,
    #[case] expected: Option<&str>,
) {
    let catalog = load(v10(json!({"$defs": defs, "functions": {"f": {
        "type": "object",
        "returnType": "string",
        "properties": {
            "@call": {"const": "f"},
            "args": {"type": "object", "properties": properties, "required": ["a"]}
        }
    }}})))
    .unwrap();

    let missing = catalog
        .function("f")
        .unwrap()
        .missing_argument(&args(json!({})));

    assert_that!(missing).is_equal_to(expected);
}

#[rstest]
#[case::declared_open_schema("open", json!({"value": "x"}))]
#[case::no_args_schema("bare", json!({"anything": [1, {"a": null}]}))]
#[case::open_schema_unknown_property("open", json!({"other": 1}))]
fn validate_args_accepts_what_the_schema_does_not_forbid(
    #[case] function: &str,
    #[case] input: Value,
) {
    let result = validated(function, input.clone());

    assert_that!(result.unwrap()).is_equal_to(args(input));
}

#[test]
fn validate_args_escapes_a_control_character_in_a_property_name() {
    let err = validated("quote", json!({"symbol": "GOOG", "bad\u{1b}[31m": 1})).unwrap_err();

    let text = err.to_string();
    assert_that!(text.contains('\u{1b}')).is_false();
    assert_that!(text).contains("bad\\u{1b}[31m");
}

#[test]
fn validate_args_names_the_path_of_a_nested_violation() {
    let err = validated(
        "quote",
        json!({"symbol": "GOOG", "options": {"extendedHours": "yes"}}),
    )
    .unwrap_err();

    assert_that!(err.to_string()).contains("at '/options/extendedHours'");
}

#[test]
fn validate_args_rejects_a_property_a_closed_nested_object_does_not_declare() {
    let err = validated("quote", json!({"symbol": "GOOG", "options": {"x": 1}})).unwrap_err();

    assert_that!(err.to_string()).contains("'x'");
}

#[test]
fn validate_args_leaves_the_input_unchanged() {
    let input = args(json!({"symbol": "GOOG"}));
    let catalog = catalog();

    catalog
        .function("quote")
        .unwrap()
        .validate_args(&input)
        .unwrap();

    assert_that!(input).is_equal_to(args(json!({"symbol": "GOOG"})));
}

#[test]
fn validate_args_keeps_an_explicit_null_and_rejects_it_by_type() {
    let err = validated("quote", json!({"symbol": "GOOG", "currency": null})).unwrap_err();

    assert_that!(err.to_string()).contains("at '/currency'");
}

fn defaults_catalog() -> Catalog {
    load(v10(json!({"functions": {"f": {
        "type": "object",
        "returnType": "string",
        "properties": {
            "@call": {"const": "f"},
            "args": {
                "type": "object",
                "properties": {
                    "name": {"$ref": "common_types.json#/$defs/DynamicString"},
                    "list": {"type": "array", "default": [1]},
                    "mode": {"type": "string", "default": "fast"},
                    "bad": {"type": "string", "default": 7}
                },
                "required": ["name", "list", "mode"]
            }
        }
    }}})))
    .unwrap()
}

#[test]
fn validate_args_fills_every_default_and_satisfies_required_with_them() {
    let catalog = defaults_catalog();
    let function = catalog.function("f").unwrap();

    let err = function
        .validate_args(&args(json!({"name": "n"})))
        .unwrap_err();

    // `bad` defaults to a number its own schema rejects: the default is checked too.
    assert_that!(err.to_string()).contains("at '/bad'");
}

#[test]
fn validate_args_resolves_a_ref_in_the_args_schema() {
    let catalog = defaults_catalog();
    let function = catalog.function("f").unwrap();

    let err = function
        .validate_args(&args(json!({"name": {"not": "a string"}, "bad": "ok"})))
        .unwrap_err();

    assert_that!(err.to_string()).contains("at '/name'");
    let filled = function
        .validate_args(&args(json!({"name": "n", "bad": "ok"})))
        .unwrap();
    assert_that!(filled).is_equal_to(args(
        json!({"name": "n", "bad": "ok", "list": [1], "mode": "fast"}),
    ));
}

#[test]
fn validate_args_judges_the_function_it_belongs_to() {
    let catalog = load(v10(json!({"functions": {
        "a": {"type": "object", "returnType": "string", "properties": {
            "@call": {"const": "a"},
            "args": {"type": "object", "properties": {"x": {"type": "string"}}, "required": ["x"]}}},
        "b": {"type": "object", "returnType": "string", "properties": {
            "@call": {"const": "b"},
            "args": {"type": "object", "properties": {"y": {"type": "number"}}, "required": ["y"]}}}
    }})))
    .unwrap();

    let a = catalog
        .function("a")
        .unwrap()
        .validate_args(&args(json!({"y": 1})));
    let b = catalog
        .function("b")
        .unwrap()
        .validate_args(&args(json!({"y": 1})));

    assert_that!(a.is_err()).is_true();
    assert_that!(b.is_ok()).is_true();
}

#[test]
fn validate_args_compiles_the_schema_once() {
    let catalog = catalog();
    let function = catalog.function("quote").unwrap();
    let before = compiles();

    function
        .validate_args(&args(json!({"symbol": "A"})))
        .unwrap();
    function
        .validate_args(&args(json!({"symbol": "B"})))
        .unwrap();

    assert_that!(compiles() - before).is_equal_to(1);
}

#[test]
fn validate_args_compiles_nothing_for_a_function_without_an_args_schema() {
    let catalog = catalog();
    let before = compiles();

    catalog
        .function("bare")
        .unwrap()
        .validate_args(&args(json!({})))
        .unwrap();

    assert_that!(compiles() - before).is_equal_to(0);
}

#[rstest]
#[case::wrong_type_for_declared_parameter(
    json!({"amount": {"type": "number"}}), json!(["amount"]), json!({"amount": "invalid_string_amount"}), None)]
#[case::schema_only_function_with_conforming_arguments(
    json!({"symbol": {"type": "string"}, "currency": {"type": "string", "default": "USD"}}),
    json!(["symbol"]), json!({"symbol": "GOOG"}),
    Some(json!({"symbol": "GOOG", "currency": "USD"})))]
fn validate_args_judges_the_conformance_function_shapes(
    #[case] properties: Value,
    #[case] required: Value,
    #[case] input: Value,
    #[case] expected: Option<Value>,
) {
    let catalog = load(v10(json!({"functions": {"f": {
        "type": "object",
        "returnType": "number",
        "properties": {
            "@call": {"const": "f"},
            "args": {"type": "object", "properties": properties, "required": required}
        }
    }}})))
    .unwrap();

    let result = catalog.function("f").unwrap().validate_args(&args(input));

    assert_that!(result.ok()).is_equal_to(expected.map(args));
}
