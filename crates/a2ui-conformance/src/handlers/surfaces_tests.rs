use a2ui_runtime::{Catalog, CatalogSet};
use rstest::rstest;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;

/// A processor holding surface `s1`: `root` (Column) over `t` (Text), data model `{n: 1}`.
fn processor() -> MessageProcessor {
    let document = json!({"catalogId": "c", "protocolVersion": "1.0", "components": {
        "Column": {"type": "object", "properties": {
            "children": {"$ref": "common_types.json#/$defs/ChildList"}}},
        "Text": {"type": "object", "properties": {"text": {"type": "string"}}}}});
    let mut set = CatalogSet::new();
    set.insert(Catalog::from_json(&document, None, None).unwrap())
        .unwrap();
    let mut processor = MessageProcessor::new(
        set,
        std::sync::Arc::new(a2ui_runtime::FixedClock::default()),
    );
    processor
        .handle_batch(&json!([{"version": "1.0", "createSurface": {
            "surfaceId": "s1", "catalogId": "c", "sendDataModel": true,
            "components": [
                {"id": "root", "component": "Column", "children": ["t"]},
                {"id": "t", "component": "Text", "text": "hi"}],
            "dataModel": {"n": 1}}}]))
        .unwrap();
    processor
}

fn checked(surface: Value) -> Result<(), String> {
    check(
        &processor(),
        &json!({"surfaces": {"s1": surface}}),
        "step 0",
        View::Raw,
    )
}

#[rstest]
#[case::pass(json!([{"id": "root"}, {"id": "t"}]), true)]
#[case::fail(json!([{"id": "root"}]), false)]
fn list_form_needs_the_same_count(#[case] components: Value, #[case] passes: bool) {
    let result = checked(json!({"components": components}));
    assert_that!(result.is_ok()).is_equal_to(passes);
}

#[rstest]
#[case::pass(json!(["t"]), true)]
#[case::fail(json!(["t", "u"]), false)]
fn list_form_compares_listed_values_whole(#[case] children: Value, #[case] passes: bool) {
    let components = json!([{"id": "root", "children": children}, {"id": "t"}]);
    let result = checked(json!({"components": components}));
    assert_that!(result.is_ok()).is_equal_to(passes);
}

#[rstest]
#[case::pass(json!({"t": {"text": "hi"}}), true)]
#[case::fail(json!({"t": {"text": "bye"}}), false)]
#[case::fail_unknown_id(json!({"u": {}}), false)]
fn map_form_is_a_subset_by_id(#[case] components: Value, #[case] passes: bool) {
    let result = checked(json!({"components": components}));
    assert_that!(result.is_ok()).is_equal_to(passes);
}

#[rstest]
#[case::pass(json!({"t": {"missing": null}}), true)]
#[case::fail(json!({"t": {"text": null}}), false)]
fn null_matches_only_an_absent_key(#[case] components: Value, #[case] passes: bool) {
    let result = checked(json!({"components": components}));
    assert_that!(result.is_ok()).is_equal_to(passes);
}

#[rstest]
#[case::pass(json!({"n": 1}), true)]
#[case::fail(json!({}), false)]
fn data_model_compares_the_whole_root(#[case] model: Value, #[case] passes: bool) {
    let result = checked(json!({"dataModel": model}));
    assert_that!(result.is_ok()).is_equal_to(passes);
}

#[rstest]
#[case::pass(json!({"exists": true, "sendDataModel": true, "metadata": null}), true)]
#[case::fail(json!({"exists": true, "theme": {}}), false)]
fn unknown_expectation_key_fails(#[case] surface: Value, #[case] passes: bool) {
    let result = checked(surface);
    assert_that!(result.is_ok()).is_equal_to(passes);
}

#[test]
fn absent_surface_expected_absent_passes() {
    let expected = json!({"surfaces": {"s9": {"exists": false}}});
    assert_that!(check(&processor(), &expected, "step 0", View::Raw)).is_ok();
}

#[test]
fn failure_names_the_context() {
    let result = checked(json!({"exists": false}));
    assert_that!(result.unwrap_err()).contains("step 0");
}

#[rstest]
#[case::no_surfaces(json!({}))]
#[case::empty_surfaces(json!({"surfaces": {}}))]
fn vacuous_expect_fails(#[case] expected: Value) {
    let result = check(&processor(), &expected, "step 0", View::Raw);
    assert_that!(result.unwrap_err()).contains("checks nothing");
}

/// A processor resolving nodes: `root` (Column) over `t` (a Text bound to `/name`) and `o`, an
/// orphan Text that `root` does not reach.
fn resolving() -> MessageProcessor {
    let document = json!({"catalogId": "c", "protocolVersion": "1.0", "components": {
        "Column": {"type": "object", "properties": {
            "children": {"$ref": "common_types.json#/$defs/ChildList"}}},
        "Text": {"type": "object", "properties": {
            "text": {"$ref": "common_types.json#/$defs/DynamicString"}}}}});
    let mut set = CatalogSet::new();
    set.insert(Catalog::from_json(&document, None, None).unwrap())
        .unwrap();
    let mut processor = MessageProcessor::new(
        set,
        std::sync::Arc::new(a2ui_runtime::FixedClock::default()),
    )
    .with_rules(a2ui_runtime::ValidationRules::permissive())
    .with_nodes(true);
    processor
        .handle_batch(&json!([{"version": "1.0", "createSurface": {
            "surfaceId": "s1", "catalogId": "c",
            "components": [
                {"id": "root", "component": "Column", "children": ["t"]},
                {"id": "t", "component": "Text", "text": {"@path": "/name"}},
                {"id": "o", "component": "Text", "text": {"@path": "/name"}}],
            "dataModel": {"name": "Ada"}}}]))
        .unwrap();
    processor
}

fn resolved(surface: Value) -> Result<(), String> {
    resolved_on(&resolving(), surface)
}

fn resolved_on(processor: &MessageProcessor, surface: Value) -> Result<(), String> {
    check(
        processor,
        &json!({"surfaces": {"s1": surface}}),
        "step 0",
        View::Resolved,
    )
}

#[rstest]
#[case::binding_is_evaluated(json!({"t": {"component": "Text", "text": "Ada"}}), true)]
#[case::raw_binding_is_not_the_value(json!({"t": {"text": {"@path": "/name"}}}), false)]
#[case::children_are_instance_ids(json!({"root": {"children": ["t"]}}), true)]
#[case::unreached_component_reads_as_sent(json!({"o": {"text": {"@path": "/name"}}}), true)]
fn resolved_view_reads_the_node_snapshot(#[case] components: Value, #[case] passes: bool) {
    let result = resolved(json!({"components": components}));
    assert_that!(result.is_ok()).is_equal_to(passes);
}

#[test]
fn resolved_view_of_a_processor_without_nodes_reads_components_as_sent() {
    let result = check(
        &processor(),
        &json!({"surfaces": {"s1": {"components": {"t": {"text": "hi"}}}}}),
        "step 0",
        View::Resolved,
    );
    assert_that!(result.is_ok()).is_true();
}

#[rstest]
#[case::is_valid(json!({"isValid": {"t": true}}), true)]
#[case::invalid_claim(json!({"isValid": {"t": false}}), false)]
#[case::errors(json!({"validationErrors": {"t": []}}), true)]
#[case::results(json!({"validationResults": {"t": []}}), true)]
#[case::result_is_null(json!({"validationResult": {"t": null}}), true)]
#[case::unknown_component(json!({"isValid": {"nope": true}}), false)]
fn a_node_without_checks_is_valid_and_holds_none(#[case] surface: Value, #[case] passes: bool) {
    assert_that!(resolved(surface).is_ok()).is_equal_to(passes);
}

/// A processor resolving nodes whose `root` holds `body` as its Column children, over `t`, a Text.
///
/// Column's `child` is a plain string in this catalog, so a node tree never holds the component it
/// names: the resolver drops what the raw graph reaches.
fn dropping(root: Value) -> MessageProcessor {
    let document = json!({"catalogId": "c", "protocolVersion": "1.0", "components": {
        "Column": {"type": "object", "properties": {
            "children": {"$ref": "common_types.json#/$defs/ChildList"},
            "child": {"type": "string"}}},
        "Text": {"type": "object", "properties": {"text": {"type": "string"}}}}});
    let mut set = CatalogSet::new();
    set.insert(Catalog::from_json(&document, None, None).unwrap())
        .unwrap();
    let mut processor = MessageProcessor::new(
        set,
        std::sync::Arc::new(a2ui_runtime::FixedClock::default()),
    )
    .with_rules(a2ui_runtime::ValidationRules::permissive())
    .with_nodes(true);
    processor
        .handle_batch(&json!([{"version": "1.0", "createSurface": {
            "surfaceId": "s1", "catalogId": "c",
            "components": [
                {"id": "root", "component": "Column", "children": root},
                {"id": "t", "component": "Text", "text": "hi"},
                {"id": "item", "component": "Text", "text": "row"}],
            "dataModel": {"empty": []}}}]))
        .unwrap();
    processor
}

#[rstest]
#[case::reachable_without_a_node(json!([]), json!("t"), false)]
#[case::empty_template_is_excused(json!({"componentId": "item", "path": "/empty"}), json!(null), true)]
#[case::orphan_is_excused(json!([]), json!(null), true)]
fn resolved_view_fails_a_reachable_component_without_a_node(
    #[case] children: Value,
    #[case] child: Value,
    #[case] passes: bool,
) {
    let processor = dropping(children);
    let processor = if child.is_null() {
        processor
    } else {
        let mut processor = processor;
        processor
            .handle_batch(&json!([{"version": "1.0", "updateComponents": {
                "surfaceId": "s1",
                "components": [{"id": "root", "component": "Column", "children": [], "child": child}]}}]))
            .unwrap();
        processor
    };
    let result = resolved_on(
        &processor,
        json!({"components": {"root": {"component": "Column"}}}),
    );
    assert_that!(result.is_ok()).is_equal_to(passes);
    if let Err(message) = result {
        assert_that!(message.as_str()).contains("reachable from root, but resolved to no node: t");
    }
}
