use a2ui_runtime::{Catalog, CatalogSet, FixedClock, ValidationRules};
use serde_json::json;
use speculoos::prelude::*;

use super::*;

/// A processor resolving surface `s`: `root` (Column) over `t` and the absent `late`.
fn processor(nodes: bool) -> MessageProcessor {
    let document = json!({"catalogId": "c", "protocolVersion": "1.0", "components": {
        "Column": {"type": "object", "properties": {
            "children": {"$ref": "common_types.json#/$defs/ChildList"}}},
        "Text": {"type": "object", "properties": {
            "text": {"$ref": "common_types.json#/$defs/DynamicString"}}}}});
    let mut set = CatalogSet::new();
    set.insert(Catalog::from_json(&document, None, None).unwrap())
        .unwrap();
    let mut processor = MessageProcessor::new(set, std::sync::Arc::new(FixedClock::default()))
        .with_rules(ValidationRules::permissive())
        .with_nodes(nodes);
    processor
        .handle_batch(&json!([{"version": "1.0", "createSurface": {
            "surfaceId": "s", "catalogId": "c", "dataModel": {"n": "x"},
            "components": [
                {"id": "root", "component": "Column", "children": ["t", "late"]},
                {"id": "t", "component": "Text", "text": {"@path": "/n"}}]}}]))
        .unwrap();
    processor
}

#[test]
fn components_render_each_node_by_instance_id_with_resolved_props() {
    let found = components(&processor(true), "s");
    assert_that!(found.get("t").cloned()).is_equal_to(Some(json!(
        {"id": "t", "component": "Text", "text": "x"}
    )));
    assert_that!(found.get("root").cloned()).is_equal_to(Some(json!(
        {"id": "root", "component": "Column", "children": ["t", "late"]}
    )));
}

#[test]
fn components_leave_out_a_pending_node() {
    let found = components(&processor(true), "s");
    assert_that!(found.contains_key("late")).is_false();
}

#[test]
fn components_of_a_processor_without_nodes_are_none() {
    assert_that!(components(&processor(false), "s").is_empty()).is_true();
}

#[test]
fn validation_of_a_node_without_checks_is_valid_and_empty() {
    let processor = processor(true);
    let nodes = reachable(&processor, "s");
    let read = |key| validation(&nodes, "t", key);
    assert_that!(read("isValid")).is_equal_to(Some(json!(true)));
    assert_that!(read("validationErrors")).is_equal_to(Some(json!([])));
    assert_that!(read("validationResults")).is_equal_to(Some(json!([])));
    assert_that!(read("validationResult")).is_equal_to(Some(json!(null)));
    assert_that!(read("other")).is_none();
}

#[test]
fn validation_of_a_component_with_no_node_is_none() {
    let processor = processor(true);
    let nodes = reachable(&processor, "s");
    assert_that!(validation(&nodes, "late", "isValid")).is_none();
}
