use rstest::rstest;
use serde_json::Value;
use speculoos::prelude::*;

use super::{GLYPHS, MAX_PATH, glyph, valid_path};

/// The Icon names the basic catalog's `name` enum lists, in its order.
fn catalog_names() -> Vec<String> {
    let catalog: Value =
        serde_json::from_str(include_str!("../../a2ui-catalog-basic/catalog.json"))
            .expect("the catalog is JSON");
    catalog
        .pointer("/components/Icon/properties/name/oneOf/0/enum")
        .and_then(Value::as_array)
        .expect("the Icon name enum")
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

#[test]
fn glyphs_name_exactly_the_catalog_s_icons() {
    let mut names = catalog_names();
    names.sort_unstable();
    let table: Vec<String> = GLYPHS.iter().map(|(name, _)| (*name).to_owned()).collect();

    assert_that!(table).is_equal_to(names);
}

#[test]
fn glyphs_are_sorted_so_the_lookup_finds_every_name() {
    for (name, path) in GLYPHS {
        assert_that!(glyph(name)).is_equal_to(Some((name, path)));
    }
}

#[test]
fn glyphs_each_pass_the_path_check() {
    for (name, path) in GLYPHS {
        assert_that!(valid_path(path)).named(name).is_true();
    }
}

#[rstest]
#[case::unknown("rocket")]
#[case::wrong_case("Check")]
#[case::empty("")]
#[case::hostile("<script>alert(1)</script>")]
#[case::snake_case_material_name("arrow_back")]
fn glyph_of_a_name_outside_the_table_is_none(#[case] name: &str) {
    assert_that!(glyph(name)).is_none();
}

#[rstest]
#[case::moves_and_lines("M0 0L10 10z")]
#[case::relative_move("m1,2 l3,4")]
#[case::leading_whitespace(" \n M0 0")]
#[case::every_command("M0 0L1 1H2V3C1 2 3 4 5 6S1 2 3 4Q1 2 3 4T5 6A1 1 0 0 1 2 2Z")]
#[case::signs_and_exponents("M-1.5e3+2 .5-.5E-2 1.")]
#[case::packed_numbers("M1.5.5-2")]
#[case::commas_and_tabs("M1,2\t3,4")]
fn valid_path_accepts_path_data(#[case] path: &str) {
    assert_that!(valid_path(path)).is_true();
}

#[rstest]
#[case::empty("")]
#[case::blank("  ")]
#[case::no_move_first("L0 0")]
#[case::number_first("0 0")]
#[case::markup("M0 0\"/><script>alert(1)</script>")]
#[case::url("M0 0 url(#x)")]
#[case::unknown_letter("M0 0 X1 1")]
#[case::lone_dot("M0 0 .")]
#[case::lone_sign("M0 0 -")]
#[case::bare_exponent("M0 0 e5")]
#[case::dangling_exponent("M0 1e")]
#[case::semicolon("M0 0;L1 1")]
#[case::non_ascii_digit("M0 ٣")]
fn valid_path_refuses_anything_else(#[case] path: &str) {
    assert_that!(valid_path(path)).is_false();
}

#[test]
fn valid_path_refuses_past_its_length_limit() {
    let at_limit = format!("M{}", "0".repeat(MAX_PATH - 1));
    let past_limit = format!("M{}", "0".repeat(MAX_PATH));

    assert_that!(valid_path(&at_limit)).is_true();
    assert_that!(valid_path(&past_limit)).is_false();
}
