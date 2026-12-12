use speculoos::prelude::*;

use super::*;

pub(super) const ALL: [AxeRule; 4] = [
    AxeRule::ButtonName,
    AxeRule::AriaValidAttrValue,
    AxeRule::AriaAllowedAttr,
    AxeRule::AriaHiddenFocus,
];

pub(super) fn body(child: DomSnapshot) -> DomSnapshot {
    DomSnapshot::new("body").child(child)
}

pub(super) fn el(tag: &str) -> DomSnapshot {
    DomSnapshot::new(tag)
}

/// The rules `root` breaks, as `rule-id at address` lines.
pub(super) fn broken(root: &DomSnapshot, rules: &[AxeRule]) -> Vec<String> {
    a11y_check(root, rules)
        .iter()
        .map(|violation| format!("{} at {}", violation.rule.id(), violation.at))
        .collect()
}

/// The page the renderer gives `test_accessibility_attributes_plumbing`: a Button named by
/// `aria-label`, described by a visually-hidden element, and a polite live Text.
fn plumbing_page() -> DomSnapshot {
    DomSnapshot::new("body").child(
        el("div")
            .child(
                el("button")
                    .attr("aria-label", "Mute Notifications")
                    .attr("aria-describedby", "a2ui-0-2-description")
                    .child(el("span").text("Mute")),
            )
            .child(
                el("span")
                    .attr("id", "a2ui-0-2-description")
                    .attr("class", "a2ui-visually-hidden")
                    .text("Silences notifications about this conversation"),
            )
            .child(
                el("span")
                    .attr("aria-live", "polite")
                    .text("Status: Active"),
            ),
    )
}

#[test]
fn a11y_check_renderer_shaped_page_passes_every_rule() {
    assert_that!(broken(&plumbing_page(), &ALL)).is_empty();
}

#[test]
fn a11y_check_no_rule_finds_nothing() {
    let page = body(el("button"));
    assert_that!(broken(&page, &[])).is_empty();
}

// button-name

#[test]
fn button_name_button_with_no_name_fails() {
    let page = body(el("div").child(el("button").child(el("span"))));
    assert_that!(broken(&page, &[AxeRule::ButtonName]))
        .is_equal_to(vec!["button-name at body/div[0]/button[0]".to_owned()]);
}

#[test]
fn button_name_role_button_with_no_name_fails() {
    let page = body(el("div").attr("role", "button").attr("tabindex", "0"));
    assert_that!(broken(&page, &[AxeRule::ButtonName])).has_length(1);
}

#[test]
fn button_name_blank_label_and_text_fail() {
    let page = body(el("button").attr("aria-label", "  ").text(" "));
    assert_that!(broken(&page, &[AxeRule::ButtonName])).has_length(1);
}

#[test]
fn button_name_text_of_a_descendant_names_it() {
    let page = body(el("button").child(el("span").text("Send")));
    assert_that!(broken(&page, &[AxeRule::ButtonName])).is_empty();
}

#[test]
fn button_name_aria_label_names_it() {
    let page = body(el("button").attr("aria-label", "Send"));
    assert_that!(broken(&page, &[AxeRule::ButtonName])).is_empty();
}

#[test]
fn button_name_labelledby_a_texted_element_names_it() {
    let page = body(
        el("div")
            .child(el("button").attr("aria-labelledby", "l"))
            .child(el("span").attr("id", "l").text("Send")),
    );
    assert_that!(broken(&page, &[AxeRule::ButtonName])).is_empty();
}

#[test]
fn button_name_labelledby_a_missing_or_empty_element_fails() {
    let page = body(
        el("div")
            .child(el("button").attr("aria-labelledby", "gone empty"))
            .child(el("span").attr("id", "empty")),
    );
    assert_that!(broken(&page, &[AxeRule::ButtonName])).has_length(1);
}

#[test]
fn button_name_title_names_it() {
    let page = body(el("button").attr("title", "Send"));
    assert_that!(broken(&page, &[AxeRule::ButtonName])).is_empty();
}

#[test]
fn button_name_text_under_aria_hidden_does_not_name_it() {
    let page = body(el("button").child(el("span").attr("aria-hidden", "true").text("x")));
    assert_that!(broken(&page, &[AxeRule::ButtonName])).has_length(1);
}

#[test]
fn button_name_aria_hidden_button_is_still_checked() {
    let page = body(el("div").attr("aria-hidden", "true").child(el("button")));
    assert_that!(broken(&page, &[AxeRule::ButtonName])).has_length(1);
}

#[test]
fn button_name_child_aria_label_or_img_alt_names_it() {
    let page = body(
        el("div")
            .child(el("button").child(el("svg").attr("role", "img").attr("aria-label", "Close")))
            .child(el("button").child(el("img").attr("alt", "Save"))),
    );
    assert_that!(broken(&page, &[AxeRule::ButtonName])).is_empty();
}

#[test]
fn button_name_decorative_img_does_not_name_it() {
    let page = body(el("button").child(el("img").attr("alt", "")));
    assert_that!(broken(&page, &[AxeRule::ButtonName])).has_length(1);
}

#[test]
fn button_name_labelledby_target_aria_label_names_it() {
    let page = body(
        el("div")
            .child(el("button").attr("aria-labelledby", "l"))
            .child(el("span").attr("id", "l").attr("aria-label", "Send")),
    );
    assert_that!(broken(&page, &[AxeRule::ButtonName])).is_empty();
}

#[test]
fn button_name_input_buttons_use_value_alt_or_default_label() {
    let page = body(
        el("form")
            .child(el("input").attr("type", "button").attr("value", "Save"))
            .child(el("input").attr("type", "submit"))
            .child(el("input").attr("type", "reset"))
            .child(el("input").attr("type", "image").attr("alt", "Go")),
    );
    assert_that!(broken(&page, &[AxeRule::ButtonName])).is_empty();
}

#[test]
fn button_name_input_button_without_value_or_alt_fails() {
    let page = body(
        el("form")
            .child(el("input").attr("type", "button"))
            .child(el("input").attr("type", "image")),
    );
    assert_that!(broken(&page, &[AxeRule::ButtonName])).has_length(2);
}

#[test]
fn button_name_button_with_another_role_is_still_checked() {
    let page = body(el("button").attr("role", "tab"));
    assert_that!(broken(&page, &[AxeRule::ButtonName])).has_length(1);
}

#[test]
fn button_name_hidden_button_is_not_checked() {
    let page = body(el("div").attr("hidden", "").child(el("button")));
    assert_that!(broken(&page, &[AxeRule::ButtonName])).is_empty();
}

// aria-valid-attr-value

#[test]
fn valid_attr_value_bad_token_fails() {
    let page = body(el("span").attr("aria-live", "loud"));
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue]))
        .is_equal_to(vec!["aria-valid-attr-value at body/span[0]".to_owned()]);
}

#[test]
fn valid_attr_value_bad_boolean_fails() {
    let page = body(el("div").attr("aria-hidden", "yes"));
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).has_length(1);
}

#[test]
fn valid_attr_value_dangling_idref_fails() {
    let page = body(el("button").attr("aria-describedby", "nowhere").text("Go"));
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).has_length(1);
}

#[test]
fn valid_attr_value_one_dangling_id_among_several_fails() {
    let page = body(
        el("div")
            .child(
                el("button")
                    .attr("aria-describedby", "d nowhere")
                    .text("Go"),
            )
            .child(el("span").attr("id", "d")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).has_length(1);
}

#[test]
fn valid_attr_value_dangling_single_idref_fails() {
    let page = body(el("span").attr("aria-details", "nowhere"));
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).has_length(1);
}

#[test]
fn valid_attr_value_reference_to_a_duplicated_id_fails() {
    let page = body(
        el("div")
            .child(el("button").attr("aria-describedby", "d").text("Go"))
            .child(el("span").attr("id", "d"))
            .child(el("span").attr("id", "d")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).has_length(1);
}

#[test]
fn valid_attr_value_aria_hidden_element_is_still_checked() {
    let page = body(
        el("div")
            .attr("aria-hidden", "true")
            .child(el("span").attr("aria-live", "x")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).has_length(1);
}

#[test]
fn valid_attr_value_controls_of_an_unselected_tab_may_be_absent() {
    let page = body(
        el("div")
            .attr("role", "tablist")
            .child(
                el("button")
                    .attr("role", "tab")
                    .attr("aria-selected", "false")
                    .attr("aria-controls", "absent")
                    .text("A"),
            )
            .child(
                el("button")
                    .attr("aria-expanded", "false")
                    .attr("aria-controls", "absent")
                    .text("B"),
            ),
    );
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).is_empty();
}

#[test]
fn valid_attr_value_controls_of_a_selected_tab_must_exist() {
    let page = body(
        el("button")
            .attr("role", "tab")
            .attr("aria-selected", "true")
            .attr("aria-controls", "absent")
            .text("A"),
    );
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).has_length(1);
}

#[test]
fn valid_attr_value_not_a_number_fails() {
    let page = body(
        el("div")
            .attr("role", "slider")
            .attr("aria-valuenow", "half"),
    );
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).has_length(1);
}

#[test]
fn valid_attr_value_unknown_aria_attribute_fails() {
    let page = body(el("div").attr("aria-labell", "x"));
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).has_length(1);
}

#[test]
fn valid_attr_value_valid_values_pass() {
    let page = body(
        el("div")
            .attr("role", "slider")
            .attr("aria-valuenow", "2.5")
            .attr("aria-orientation", "vertical")
            .attr("aria-live", "assertive")
            .attr("aria-hidden", "false")
            .attr("aria-describedby", "d")
            .child(el("span").attr("id", "d")),
    );
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).is_empty();
}

#[test]
fn valid_attr_value_non_aria_attribute_is_ignored() {
    let page = body(el("div").attr("data-state", "anything"));
    assert_that!(broken(&page, &[AxeRule::AriaValidAttrValue])).is_empty();
}

// AxeRule

#[test]
fn axe_rule_parse_round_trips_the_four_ids() {
    for rule in ALL {
        assert_that!(AxeRule::parse(rule.id())).is_equal_to(Ok(rule));
    }
}

#[test]
fn axe_rule_parse_unknown_id_is_an_error() {
    assert_that!(AxeRule::parse("color-contrast")).is_equal_to(Err(
        "axe rule `color-contrast` has no Rust checker".to_owned(),
    ));
}

#[test]
fn violation_display_names_rule_place_and_reason() {
    let violations = a11y_check(&body(el("button")), &[AxeRule::ButtonName]);
    assert_that!(violations[0].to_string())
        .is_equal_to("button-name at body/button[0]: a button with no accessible name".to_owned());
}
