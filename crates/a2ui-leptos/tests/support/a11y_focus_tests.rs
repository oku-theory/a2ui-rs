//! `aria-allowed-attr` and `aria-hidden-focus`; the helpers live in `a11y_tests`.

use speculoos::prelude::*;

use super::AxeRule;
use super::a11y_tests::{ALL, body, broken, el};

// aria-allowed-attr

#[test]
fn allowed_attr_role_attribute_on_the_wrong_role_fails() {
    let page = body(el("div").attr("aria-checked", "true"));
    assert_that!(broken(&page, &[AxeRule::AriaAllowedAttr]))
        .is_equal_to(vec!["aria-allowed-attr at body/div[0]".to_owned()]);
}

#[test]
fn allowed_attr_pressed_on_a_checkbox_fails() {
    let page = body(
        el("input")
            .attr("type", "checkbox")
            .attr("aria-pressed", "true"),
    );
    assert_that!(broken(&page, &[AxeRule::AriaAllowedAttr])).has_length(1);
}

#[test]
fn allowed_attr_role_attribute_on_its_role_passes() {
    let page = body(
        el("div")
            .child(el("button").attr("aria-pressed", "true").text("B"))
            .child(el("div").attr("role", "tab").attr("aria-selected", "true"))
            .child(
                el("input")
                    .attr("type", "range")
                    .attr("aria-valuetext", "low"),
            ),
    );
    assert_that!(broken(&page, &[AxeRule::AriaAllowedAttr])).is_empty();
}

#[test]
fn allowed_attr_global_attribute_passes_anywhere() {
    let page = body(
        el("span")
            .attr("aria-live", "polite")
            .attr("aria-label", "L")
            .attr("aria-hidden", "false"),
    );
    assert_that!(broken(&page, &[AxeRule::AriaAllowedAttr])).is_empty();
}

#[test]
fn allowed_attr_aria_hidden_element_is_still_checked() {
    let page = body(
        el("div")
            .attr("aria-hidden", "true")
            .child(el("div").attr("aria-pressed", "true")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaAllowedAttr])).has_length(1);
}

#[test]
fn allowed_attr_explicit_role_overrides_the_tag() {
    let page = body(
        el("button")
            .attr("role", "tab")
            .attr("aria-pressed", "true"),
    );
    assert_that!(broken(&page, &[AxeRule::AriaAllowedAttr])).has_length(1);
}

// aria-hidden-focus

#[test]
fn hidden_focus_button_under_aria_hidden_fails() {
    let page = body(
        el("div")
            .attr("aria-hidden", "true")
            .child(el("button").text("B")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaHiddenFocus])).is_equal_to(vec![
        "aria-hidden-focus at body/div[0]/button[0]".to_owned(),
    ]);
}

#[test]
fn hidden_focus_aria_hidden_focusable_itself_fails() {
    let page = body(el("a").attr("href", "#").attr("aria-hidden", "true"));
    assert_that!(broken(&page, &[AxeRule::AriaHiddenFocus])).has_length(1);
}

#[test]
fn hidden_focus_tabindex_zero_under_aria_hidden_fails() {
    let page = body(
        el("div")
            .attr("aria-hidden", "true")
            .child(el("span").attr("tabindex", "0")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaHiddenFocus])).has_length(1);
}

#[test]
fn hidden_focus_contenteditable_under_aria_hidden_fails() {
    let page = body(
        el("div")
            .attr("aria-hidden", "true")
            .child(el("div").attr("contenteditable", "true"))
            .child(el("p").attr("contenteditable", "")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaHiddenFocus])).has_length(2);
}

#[test]
fn hidden_focus_inert_subtree_passes() {
    let page = body(
        el("div")
            .attr("aria-hidden", "true")
            .attr("inert", "")
            .child(el("button").text("B")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaHiddenFocus])).is_empty();
}

#[test]
fn hidden_focus_hidden_attribute_without_inert_fails() {
    let page = body(
        el("div")
            .attr("aria-hidden", "true")
            .attr("hidden", "")
            .child(el("input")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaHiddenFocus])).has_length(1);
}

#[test]
fn hidden_focus_decision_144_hidden_node_passes() {
    let page = body(
        el("div")
            .attr("hidden", "")
            .attr("aria-hidden", "true")
            .attr("inert", "")
            .child(el("button").text("B")),
    );
    assert_that!(broken(&page, &ALL)).is_empty();
}

#[test]
fn hidden_focus_disabled_control_with_tabindex_passes() {
    let page = body(
        el("div")
            .attr("aria-hidden", "true")
            .child(
                el("button")
                    .attr("disabled", "")
                    .attr("tabindex", "0")
                    .text("B"),
            )
            .child(el("input").attr("type", "hidden").attr("tabindex", "0")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaHiddenFocus])).is_empty();
}

#[test]
fn hidden_focus_aria_disabled_button_stays_focusable_and_fails() {
    let page = body(
        el("div")
            .attr("aria-hidden", "true")
            .child(el("button").attr("aria-disabled", "true").text("B")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaHiddenFocus])).has_length(1);
}

#[test]
fn hidden_focus_disabled_or_negative_tabindex_passes() {
    let page = body(
        el("div")
            .attr("aria-hidden", "true")
            .child(el("button").attr("disabled", "").text("B"))
            .child(el("button").attr("tabindex", "-1").text("C")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaHiddenFocus])).is_empty();
}

#[test]
fn hidden_focus_focusable_outside_aria_hidden_passes() {
    let page = body(el("div").child(el("button").text("B")));
    assert_that!(broken(&page, &[AxeRule::AriaHiddenFocus])).is_empty();
}
