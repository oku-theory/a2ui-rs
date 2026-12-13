use speculoos::prelude::*;

use super::Inline::{Code, Em, Strong, Text};
use super::{Inline, MAX_DEPTH, parse};

fn text(value: &str) -> Inline {
    Text(value.to_owned())
}

#[test]
fn parse_plain_text_is_one_paragraph_of_text() {
    assert_that!(parse("Hello")).is_equal_to(vec![vec![text("Hello")]]);
}

#[test]
fn parse_empty_text_has_no_paragraph() {
    assert_that!(parse("")).is_empty();
    assert_that!(parse(" \n\t\n")).is_empty();
}

#[test]
fn parse_markers_make_strong_em_and_code() {
    assert_that!(parse("a **b** *c* `d`")).is_equal_to(vec![vec![
        text("a "),
        Strong(vec![text("b")]),
        text(" "),
        Em(vec![text("c")]),
        text(" "),
        Code("d".to_owned()),
    ]]);
}

#[test]
fn parse_em_inside_strong_nests() {
    assert_that!(parse("**a *b* c**")).is_equal_to(vec![vec![Strong(vec![
        text("a "),
        Em(vec![text("b")]),
        text(" c"),
    ])]]);
}

#[test]
fn parse_code_content_is_never_parsed() {
    assert_that!(parse("`**x**`")).is_equal_to(vec![vec![Code("**x**".to_owned())]]);
}

#[test]
fn parse_unclosed_or_empty_markers_stay_text() {
    assert_that!(parse("**a")).is_equal_to(vec![vec![text("**a")]]);
    assert_that!(parse("*a")).is_equal_to(vec![vec![text("*a")]]);
    assert_that!(parse("``")).is_equal_to(vec![vec![text("``")]]);
    assert_that!(parse("** **")).is_equal_to(vec![vec![text("** **")]]);
    assert_that!(parse("2 * 3 * 4")).is_equal_to(vec![vec![text("2 * 3 * 4")]]);
}

#[test]
fn parse_strong_inside_em_and_an_intraword_asterisk_resolve() {
    assert_that!(parse("*a **b** c*")).is_equal_to(vec![vec![Em(vec![
        text("a "),
        Strong(vec![text("b")]),
        text(" c"),
    ])]]);
    assert_that!(parse("**snake*case**")).is_equal_to(vec![vec![Strong(vec![text("snake*case")])]]);
    assert_that!(parse("a ** b**")).is_equal_to(vec![vec![text("a ** b**")]]);
}

#[test]
fn parse_markers_inside_code_never_close_a_run() {
    assert_that!(parse("*a `*` b*")).is_equal_to(vec![vec![Em(vec![
        text("a "),
        Code("*".to_owned()),
        text(" b"),
    ])]]);
}

#[test]
fn parse_blank_line_separates_paragraphs_and_single_newline_does_not() {
    assert_that!(parse("one\ntwo\n  \nthree"))
        .is_equal_to(vec![vec![text("one\ntwo")], vec![text("three")]]);
}

#[test]
fn parse_html_links_and_images_stay_text() {
    let hostile = "<script>x()</script> [a](javascript:x) ![i](data:x) <img onerror=x>";
    assert_that!(parse(hostile)).is_equal_to(vec![vec![text(hostile)]]);
}

#[test]
fn parse_nesting_past_the_depth_cap_reads_markers_as_text() {
    let deep = format!(
        "{}x{}",
        "**".repeat(MAX_DEPTH + 2),
        "**".repeat(MAX_DEPTH + 2)
    );

    let mut runs = parse(&deep).remove(0);
    let mut depth = 0;
    while let [Strong(inner)] = runs.as_slice() {
        runs = inner.clone();
        depth += 1;
    }

    assert_that!(depth).is_equal_to(MAX_DEPTH);
    assert_that!(
        runs.iter()
            .any(|run| matches!(run, Text(t) if t.contains("**")))
    )
    .is_true();
}

#[test]
fn parse_multibyte_text_keeps_every_character() {
    assert_that!(parse("é **ü** ∑")).is_equal_to(vec![vec![
        text("é "),
        Strong(vec![text("ü")]),
        text(" ∑"),
    ]]);
}
