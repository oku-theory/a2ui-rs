use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;
use crate::catalog::test_support::{catalog_error, load, v10};

/// The common type `name` as a `$ref`.
fn common(name: &str) -> Value {
    json!({"$ref": format!("common_types.json#/$defs/{name}")})
}

/// The step naming the property `name`.
fn key(name: &str) -> SlotStep {
    SlotStep::Key(name.to_owned())
}

/// A prop of `kind` at `steps`.
fn prop(steps: Vec<SlotStep>, kind: PropKind) -> PropSpec {
    PropSpec { steps, kind }
}

/// The props of component `C`, whose schema is `schema`, in a catalog with `defs`.
fn props_with(schema: Value, defs: Value) -> Vec<PropSpec> {
    let catalog = load(v10(json!({"components": {"C": schema}, "$defs": defs}))).unwrap();
    catalog.component("C").unwrap().props().to_vec()
}

/// The props of component `C`, whose schema has `properties`.
fn props_of(properties: Value) -> Vec<PropSpec> {
    props_with(
        json!({"type": "object", "properties": properties}),
        json!({}),
    )
}

#[test]
fn props_dynamic_string_property_is_string_binding() {
    let found = props_of(json!({"component": {"const": "C"}, "text": common("DynamicString")}));
    assert_that!(found).is_equal_to(vec![prop(
        vec![key("text")],
        PropKind::Binding(DynType::String),
    )]);
}

#[test]
fn every_dynamic_type_gives_its_binding() {
    let found = props_of(json!({
        "s": common("DynamicString"), "n": common("DynamicNumber"),
        "b": common("DynamicBoolean"), "l": common("DynamicStringList"),
        "v": common("DynamicValue"),
    }));
    let kinds: Vec<PropKind> = found.iter().map(|prop| prop.kind).collect();
    assert_that!(kinds).is_equal_to(vec![
        PropKind::Binding(DynType::String),
        PropKind::Binding(DynType::Number),
        PropKind::Binding(DynType::Boolean),
        PropKind::Binding(DynType::StringList),
        PropKind::Binding(DynType::Value),
    ]);
}

#[test]
fn child_and_children_are_kinds() {
    let found = props_of(json!({"child": common("Child"), "children": common("ChildList")}));
    assert_that!(found).is_equal_to(vec![
        prop(vec![key("child")], PropKind::Child),
        prop(vec![key("children")], PropKind::Children),
    ]);
}

#[test]
fn id_array_is_children_at_the_array() {
    let found = props_of(json!({"slots": {"type": "array", "items": common("ComponentId")}}));
    assert_that!(found).is_equal_to(vec![prop(vec![key("slots")], PropKind::Children)]);
}

#[test]
fn action_is_a_leaf_and_nothing_inside_it_is_a_prop() {
    // The real `Action` holds `event.name` and `event.context`; none is listed.
    let found = props_of(json!({"action": common("Action"), "name": {"type": "string"}}));
    assert_that!(found).is_equal_to(vec![
        prop(vec![key("action")], PropKind::Action),
        prop(vec![key("name")], PropKind::Plain),
    ]);
}

#[test]
fn checkable_mixin_gives_checks() {
    let found = props_with(
        json!({"type": "object", "allOf": [
            common("Checkable"),
            {"type": "object", "properties": {"value": common("DynamicString")}}
        ]}),
        json!({}),
    );
    assert_that!(found).is_equal_to(vec![
        prop(vec![key("checks")], PropKind::Checks),
        prop(vec![key("value")], PropKind::Binding(DynType::String)),
    ]);
}

#[test]
fn nested_positions_carry_slot_steps() {
    let found = props_of(json!({"tabs": {"type": "array", "items": {
        "type": "object",
        "properties": {"title": common("DynamicString"), "child": common("Child")}
    }}}));
    let tabs = |name: &str| vec![key("tabs"), SlotStep::Items, key(name)];
    assert_that!(found).is_equal_to(vec![
        prop(tabs("title"), PropKind::Binding(DynType::String)),
        prop(tabs("child"), PropKind::Child),
    ]);
}

#[test]
fn prefix_item_binding_is_at_its_index() {
    let found =
        props_of(json!({"pair": {"type": "array", "prefixItems": [common("DynamicNumber")]}}));
    let steps = vec![key("pair"), SlotStep::Index(0)];
    assert_that!(found).is_equal_to(vec![prop(steps, PropKind::Binding(DynType::Number))]);
}

#[test]
fn unnamed_and_envelope_properties_are_plain_or_absent() {
    let found = props_with(
        json!({"type": "object", "properties": {
            "component": {"const": "C"}, "id": {"type": "string"},
            "variant": {"type": "string"}, "weight": {"$ref": "#/$defs/Weight"}
        }}),
        json!({"Weight": {"type": "number"}}),
    );
    assert_that!(found).is_equal_to(vec![
        prop(vec![key("variant")], PropKind::Plain),
        prop(vec![key("weight")], PropKind::Plain),
    ]);
}

#[test]
fn binding_through_a_def_ref_is_found() {
    let found = props_with(
        json!({"type": "object", "properties": {"label": {"$ref": "#/$defs/Label"}}}),
        json!({"Label": common("DynamicString")}),
    );
    assert_that!(found).is_equal_to(vec![prop(
        vec![key("label")],
        PropKind::Binding(DynType::String),
    )]);
}

#[test]
fn binding_under_an_unsupported_keyword_is_plain() {
    let found = props_of(json!({"v": {"not": common("DynamicString")}}));
    assert_that!(found).is_equal_to(vec![prop(vec![key("v")], PropKind::Plain)]);
}

#[test]
fn checkable_behind_a_def_ref_is_at_checks_once() {
    let found = props_with(
        json!({"type": "object", "allOf": [{"$ref": "#/$defs/Mixin"}]}),
        json!({"Mixin": {"allOf": [common("Checkable")]}}),
    );
    assert_that!(found).is_equal_to(vec![prop(vec![key("checks")], PropKind::Checks)]);
}

#[test]
fn checkable_under_a_property_has_its_checks_inside_that_property() {
    let found = props_of(json!({"field": common("Checkable")}));
    assert_that!(found).is_equal_to(vec![prop(
        vec![key("field"), key("checks")],
        PropKind::Checks,
    )]);
}

#[test]
fn property_with_a_classified_position_is_listed_only_through_it() {
    let found = props_of(json!({"options": {"type": "array", "items": {
        "type": "object",
        "properties": {"label": common("DynamicString"), "value": {"type": "string"}}
    }}}));
    let steps = vec![key("options"), SlotStep::Items, key("label")];
    assert_that!(found).is_equal_to(vec![prop(steps, PropKind::Binding(DynType::String))]);
}

#[test]
fn one_of_branches_list_one_prop_per_kind_in_walk_order() {
    let found = props_of(json!({"v": {"oneOf": [common("DynamicString"), common("ChildList")]}}));
    assert_that!(found).is_equal_to(vec![
        prop(vec![key("v")], PropKind::Binding(DynType::String)),
        prop(vec![key("v")], PropKind::Children),
    ]);
}

#[test]
fn binding_in_a_def_behind_not_is_plain() {
    let found = props_with(
        json!({"type": "object", "properties": {"v": {"not": {"$ref": "#/$defs/B"}}}}),
        json!({"B": {"type": "object", "properties": {"x": common("DynamicString")}}}),
    );
    assert_that!(found).is_equal_to(vec![prop(vec![key("v")], PropKind::Plain)]);
}

#[test]
fn recursive_def_with_a_binding_is_the_ref_cycle_error() {
    let message = catalog_error(load(v10(json!({
        "components": {"C": {"type": "object", "properties": {"t": {"$ref": "#/$defs/T"}}}},
        "$defs": {"T": {"type": "object", "properties": {
            "s": common("DynamicString"), "next": {"$ref": "#/$defs/T"}
        }}}
    }))));
    assert_that!(message).contains("$ref cycle through '#/$defs/T'");
}

#[test]
fn button_shaped_component_has_every_kind() {
    // The shape of the basic catalog: `ComponentCommon` and `Checkable` as `allOf` mixins.
    let found = props_with(
        json!({"type": "object", "allOf": [
            common("ComponentCommon"),
            common("Checkable"),
            {"properties": {
                "component": {"const": "C"},
                "child": common("Child"),
                "items": {"type": "array", "items": common("ComponentId")},
                "label": common("DynamicString"),
                "action": common("Action"),
                "variant": {"type": "string"}
            }}
        ]}),
        json!({}),
    );
    let kinds = |kind: PropKind| found.iter().filter(|prop| prop.kind == kind).count();
    assert_that!(kinds(PropKind::Binding(DynType::String))).is_equal_to(1);
    assert_that!(kinds(PropKind::Child)).is_equal_to(1);
    assert_that!(kinds(PropKind::Children)).is_equal_to(1);
    assert_that!(kinds(PropKind::Action)).is_equal_to(1);
    assert_that!(found.contains(&prop(vec![key("checks")], PropKind::Checks))).is_true();
    assert_that!(found.contains(&prop(vec![key("variant")], PropKind::Plain))).is_true();
    assert_that!(found.contains(&prop(vec![key("accessibility")], PropKind::Plain))).is_true();
}

#[test]
fn shipped_basic_catalog_classifies_text_and_button() {
    let document: Value =
        serde_json::from_str(include_str!("../../../a2ui-catalog-basic/catalog.json")).unwrap();
    let catalog = load(document).unwrap();
    let text = catalog.component("Text").unwrap().props();
    assert_that!(text.contains(&prop(vec![key("text")], PropKind::Binding(DynType::String))))
        .is_true();
    assert_that!(text.contains(&prop(vec![key("checks")], PropKind::Checks))).is_false();
    let button = catalog.component("Button").unwrap().props();
    let kinds = |kind: PropKind| button.iter().filter(|prop| prop.kind == kind).count();
    assert_that!(kinds(PropKind::Child)).is_equal_to(1);
    assert_that!(kinds(PropKind::Action)).is_equal_to(1);
    assert_that!(button.contains(&prop(vec![key("checks")], PropKind::Checks))).is_true();
    assert_that!(kinds(PropKind::Plain)).is_greater_than(0);
}
