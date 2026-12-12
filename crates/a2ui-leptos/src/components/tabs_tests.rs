use a2ui_runtime::Prop;
use rstest::rstest;
use serde_json::json;
use speculoos::prelude::*;

use super::{moved, tabs};

#[rstest]
#[case::right("ArrowRight", 0, Some(1))]
#[case::right_wraps("ArrowRight", 2, Some(0))]
#[case::left("ArrowLeft", 1, Some(0))]
#[case::left_wraps("ArrowLeft", 0, Some(2))]
#[case::home("Home", 2, Some(0))]
#[case::end("End", 0, Some(2))]
#[case::other("Enter", 1, None)]
fn moved_key_selects_the_next_tab_and_wraps(
    #[case] key: &str,
    #[case] current: usize,
    #[case] expected: Option<usize>,
) {
    assert_that!(moved(key, current, 3)).is_equal_to(expected);
}

#[test]
fn moved_with_no_tab_is_none() {
    assert_that!(moved("Home", 0, 0)).is_none();
}

// A resolved child, a node the processor made, is read by the browser tests.
#[test]
fn tabs_list_reads_each_title_in_order_and_an_unresolved_child_as_none() {
    let tab = |title: &str| {
        Prop::Object(vec![
            ("title".to_owned(), Prop::Plain(json!(title))),
            ("child".to_owned(), Prop::Plain(json!(null))),
        ])
    };
    let prop = Prop::List(vec![tab("A"), tab("B")]);

    assert_that!(tabs(Some(prop)))
        .is_equal_to(vec![("A".to_owned(), None), ("B".to_owned(), None)]);
}

#[test]
fn tabs_not_a_list_is_empty() {
    assert_that!(tabs(Some(Prop::Plain(json!("a"))))).is_empty();
    assert_that!(tabs(None)).is_empty();
}
