use a2ui_runtime::Prop;
use rstest::rstest;
use serde_json::json;
use speculoos::prelude::*;

use super::{chosen, matches, options, unmatched};

fn option(label: &str, value: Option<&str>) -> Prop {
    let mut fields = vec![("label".to_owned(), Prop::Plain(json!(label)))];
    if let Some(value) = value {
        fields.push(("value".to_owned(), Prop::Plain(json!(value))));
    }
    Prop::Object(fields)
}

#[test]
fn options_list_reads_each_label_and_value_in_order() {
    let prop = Prop::List(vec![option("A", Some("a")), option("B", Some("b"))]);

    assert_that!(options(Some(prop))).is_equal_to(vec![
        ("A".to_owned(), "a".to_owned()),
        ("B".to_owned(), "b".to_owned()),
    ]);
}

#[test]
fn options_without_a_value_is_skipped() {
    let prop = Prop::List(vec![option("A", None), option("B", Some("b"))]);

    assert_that!(options(Some(prop))).is_equal_to(vec![("B".to_owned(), "b".to_owned())]);
}

#[test]
fn options_not_a_list_is_empty() {
    assert_that!(options(Some(Prop::Plain(json!("a"))))).is_empty();
    assert_that!(options(None)).is_empty();
}

#[test]
fn chosen_plain_array_keeps_its_strings() {
    let prop = Prop::Plain(json!(["a", 1, "b"]));

    assert_that!(chosen(Some(prop))).is_equal_to(vec!["a".to_owned(), "b".to_owned()]);
}

#[test]
fn chosen_list_keeps_its_strings() {
    let prop = Prop::List(vec![Prop::Plain(json!("a")), Prop::Plain(json!(true))]);

    assert_that!(chosen(Some(prop))).is_equal_to(vec!["a".to_owned()]);
}

#[test]
fn chosen_unset_is_empty() {
    assert_that!(chosen(None)).is_empty();
    assert_that!(chosen(Some(Prop::Plain(json!(null))))).is_empty();
}

#[test]
fn unmatched_keeps_the_held_values_no_option_has_in_order() {
    let options = [
        ("A".to_owned(), "a".to_owned()),
        ("B".to_owned(), "b".to_owned()),
    ];
    let held = ["z", "a", "y"].map(str::to_owned).to_vec();

    assert_that!(unmatched(held, &options)).is_equal_to(vec!["z".to_owned(), "y".to_owned()]);
}

#[rstest]
#[case::empty_filter("", "Option A", true)]
#[case::blank_filter("  ", "Option A", true)]
#[case::contained("tion a", "Option A", true)]
#[case::ignores_case("OPTION", "Option A", true)]
#[case::trimmed(" b ", "Option B", true)]
#[case::absent("c", "Option A", false)]
fn matches_filter_shows_labels_containing_it(
    #[case] filter: &str,
    #[case] label: &str,
    #[case] expected: bool,
) {
    assert_that!(matches(filter, label)).is_equal_to(expected);
}
