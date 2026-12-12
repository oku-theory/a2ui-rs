use std::collections::{BTreeMap, BTreeSet};

use speculoos::prelude::*;

use super::*;

fn attrs(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

/// A tag, its attributes, and the role it should have.
type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], Option<&'a str>);

fn role_of(tag: &str, pairs: &[(&str, &str)]) -> Option<String> {
    role(tag, &attrs(pairs))
}

fn allowed_on(name: &str, role: &str) -> bool {
    attribute(name)
        .is_some_and(|attribute| attribute.roles.is_none_or(|roles| roles.contains(&role)))
}

#[test]
fn role_explicit_role_wins_over_the_tag() {
    assert_that!(role_of("button", &[("role", "tab")])).is_equal_to(Some("tab".to_owned()));
}

#[test]
fn role_skips_unknown_tokens_to_the_first_aria_role() {
    assert_that!(role_of("div", &[("role", "fancy switch")]))
        .is_equal_to(Some("switch".to_owned()));
}

#[test]
fn role_explicit_role_is_case_insensitive() {
    assert_that!(role_of("div", &[("role", "SWITCH")])).is_equal_to(Some("switch".to_owned()));
}

#[test]
fn role_unknown_tokens_only_fall_back_to_the_implicit_role() {
    assert_that!(role_of("button", &[("role", "fancy")])).is_equal_to(Some("button".to_owned()));
}

#[test]
fn role_implicit_roles_of_the_renderer_elements() {
    let cases: [Case<'_>; 22] = [
        ("button", &[], Some("button")),
        ("a", &[("href", "#")], Some("link")),
        ("a", &[], None),
        ("dialog", &[], Some("dialog")),
        ("h2", &[], Some("heading")),
        ("hr", &[], Some("separator")),
        ("img", &[("alt", "")], Some("presentation")),
        ("img", &[("alt", "x")], Some("img")),
        ("ul", &[], Some("list")),
        ("li", &[], Some("listitem")),
        ("fieldset", &[], Some("group")),
        ("tr", &[], Some("row")),
        ("th", &[], Some("columnheader")),
        ("select", &[], Some("combobox")),
        ("select", &[("multiple", "")], Some("listbox")),
        ("select", &[("size", "4")], Some("listbox")),
        ("textarea", &[], Some("textbox")),
        ("progress", &[], Some("progressbar")),
        ("input", &[], Some("textbox")),
        (
            "input",
            &[("type", "text"), ("list", "l")],
            Some("combobox"),
        ),
        ("input", &[("type", "date")], None),
        ("div", &[], None),
    ];
    for (tag, pairs, expected) in cases {
        assert_that!(role_of(tag, pairs))
            .named(tag)
            .is_equal_to(expected.map(str::to_owned));
    }
}

#[test]
fn role_input_types() {
    let cases = [
        ("checkbox", Some("checkbox")),
        ("radio", Some("radio")),
        ("RANGE", Some("slider")),
        ("number", Some("spinbutton")),
        ("search", Some("searchbox")),
        ("email", Some("textbox")),
        ("submit", Some("button")),
        ("password", None),
        ("time", None),
    ];
    for (kind, expected) in cases {
        assert_that!(role_of("input", &[("type", kind)]))
            .named(kind)
            .is_equal_to(expected.map(str::to_owned));
    }
}

#[test]
fn attribute_subclass_roles_inherit_their_attributes() {
    for (name, role) in [
        ("aria-expanded", "switch"),
        ("aria-expanded", "menuitemcheckbox"),
        ("aria-readonly", "searchbox"),
        ("aria-readonly", "switch"),
        ("aria-readonly", "treegrid"),
        ("aria-required", "searchbox"),
        ("aria-required", "switch"),
        ("aria-checked", "switch"),
        ("aria-selected", "tab"),
        ("aria-valuetext", "slider"),
        ("aria-rowcount", "grid"),
        ("aria-colindex", "gridcell"),
        ("aria-rowindex", "row"),
    ] {
        assert_that!(allowed_on(name, role))
            .named(&format!("{name} on {role}"))
            .is_true();
    }
}

#[test]
fn attribute_role_specific_is_refused_elsewhere() {
    for (name, role) in [
        ("aria-pressed", "checkbox"),
        ("aria-checked", "button"),
        ("aria-valuetext", "textbox"),
        ("aria-colspan", "row"),
        ("aria-modal", "group"),
    ] {
        assert_that!(allowed_on(name, role))
            .named(&format!("{name} on {role}"))
            .is_false();
    }
}

#[test]
fn attribute_globals_and_unknowns() {
    assert_that!(attribute("aria-live").map(|a| a.roles)).is_equal_to(Some(None));
    assert_that!(attribute("aria-labell").is_none()).is_true();
}

#[test]
fn valid_value_each_type() {
    let ids: BTreeSet<String> = ["a".to_owned(), "b".to_owned()].into();
    let cases = [
        (ValueType::Boolean, "true", true),
        (ValueType::Boolean, "undefined", false),
        (ValueType::OptionalBoolean, "undefined", true),
        (ValueType::OptionalBoolean, "mixed", false),
        (ValueType::Tristate, "mixed", true),
        (ValueType::Tristate, "undefined", true),
        (ValueType::Tristate, "yes", false),
        (ValueType::Token(&["polite", "off"]), " polite ", true),
        (ValueType::Token(&["polite", "off"]), "loud", false),
        (ValueType::IdRef, "a", true),
        (ValueType::IdRef, "c", false),
        (ValueType::IdRefs, "a b", true),
        (ValueType::IdRefs, "a c", false),
        (ValueType::IdRefs, "  ", false),
        (ValueType::Integer, "3", true),
        (ValueType::Integer, "3.5", false),
        (ValueType::Number, "3.5", true),
        (ValueType::Number, "inf", false),
        (ValueType::String, "", true),
    ];
    for (kind, value, expected) in cases {
        assert_that!(valid_value(kind, value, &ids))
            .named(&format!("{kind:?} {value:?}"))
            .is_equal_to(expected);
    }
}
