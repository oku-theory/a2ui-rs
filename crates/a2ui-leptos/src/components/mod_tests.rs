use a2ui_runtime::Prop;
use serde_json::json;
use speculoos::prelude::*;

use super::layout::{ALIGN, AXIS, JUSTIFY};
use super::list::DIRECTIONS;
use super::text::VARIANTS;
use super::{string, token, value};

fn plain(value: serde_json::Value) -> Option<Prop> {
    Some(Prop::Plain(value))
}

#[test]
fn value_reads_plain_props_and_skips_nodes() {
    assert_that!(value(plain(json!("a")))).is_equal_to(Some(json!("a")));
    assert_that!(value(Some(Prop::Nodes(Vec::new())))).is_none();
    assert_that!(value(None)).is_none();
}

#[test]
fn string_of_a_non_string_is_empty() {
    assert_that!(string(plain(json!("Hi")))).is_equal_to("Hi".to_owned());
    assert_that!(string(plain(json!(3)))).is_empty();
    assert_that!(string(plain(json!(null)))).is_empty();
    assert_that!(string(None)).is_empty();
}

#[test]
fn token_in_the_set_is_kept_and_any_other_is_the_default() {
    assert_that!(token(plain(json!("caption")), &VARIANTS, "body")).is_equal_to("caption");
    assert_that!(token(plain(json!("x\" onclick=\"y")), &VARIANTS, "body")).is_equal_to("body");
    assert_that!(token(plain(json!("Caption")), &VARIANTS, "body")).is_equal_to("body");
    assert_that!(token(plain(json!(1)), &VARIANTS, "body")).is_equal_to("body");
    assert_that!(token(None, &VARIANTS, "body")).is_equal_to("body");
}

#[test]
fn token_sets_match_the_catalog_enums() {
    let catalog: serde_json::Value =
        serde_json::from_str(a2ui_catalog_basic::CATALOG_JSON).unwrap();
    let enum_of = |component: &str, prop: &str| -> Vec<String> {
        let mut values: Vec<String> = catalog["components"][component]["properties"][prop]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect();
        values.sort();
        values
    };
    let sorted = |set: &[&str]| {
        let mut set: Vec<String> = set.iter().map(|token| (*token).to_owned()).collect();
        set.sort();
        set
    };

    assert_that!(sorted(&VARIANTS)).is_equal_to(enum_of("Text", "variant"));
    assert_that!(sorted(&JUSTIFY)).is_equal_to(enum_of("Row", "justify"));
    assert_that!(sorted(&JUSTIFY)).is_equal_to(enum_of("Column", "justify"));
    assert_that!(sorted(&ALIGN)).is_equal_to(enum_of("Row", "align"));
    assert_that!(sorted(&ALIGN)).is_equal_to(enum_of("Column", "align"));
    assert_that!(sorted(&AXIS)).is_equal_to(enum_of("Divider", "axis"));
    assert_that!(sorted(&DIRECTIONS)).is_equal_to(enum_of("List", "direction"));
    assert_that!(sorted(&ALIGN)).is_equal_to(enum_of("List", "align"));
}
