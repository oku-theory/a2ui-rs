//! Regressions found by the final review of Plan 5.

use super::*;
use crate::NodeChange;

#[test]
fn failed_batch_delivers_the_calls_of_its_applied_messages_with_the_next_outcome() {
    let mut processor = processor(true);
    let batch = json!([
        {"version": V, "createSurface": {"surfaceId": "s", "catalogId": "t", "components":
            [{"id": "root", "component": "Text", "text": ask()}]}},
        {"version": V}
    ]);
    processor.handle_batch(&batch).unwrap_err();
    assert_that!(processor.calls.in_flight()).is_equal_to(1);

    let outcome = processor.handle(&set("/n", json!(1))).unwrap();

    assert_that!(outcome.outbound.len()).is_equal_to(1);
    let next = processor.handle(&set("/n", json!(2))).unwrap();
    assert_that!(next.outbound.is_empty()).is_true();
}

#[test]
fn disposed_surface_builds_no_tree_from_later_messages() {
    let mut processor = built(
        json!([{"id": "root", "component": "Text", "text": {"@path": "/n"}}]),
        json!({"n": 1}),
    );
    processor.dispose_surface("s");

    for message in [
        update(json!([{"id": "root", "component": "Text", "text": ask()}])),
        set("/n", json!(2)),
    ] {
        let outcome = processor.handle(&message).unwrap();
        assert_that!(outcome.changes.nodes.is_empty()).is_true();
        assert_that!(outcome.outbound.is_empty()).is_true();
        assert_that!(processor.root("s").is_none()).is_true();
    }
    assert_that!(
        processor
            .remove_component("s", "root")
            .unwrap()
            .changes
            .nodes
            .is_empty()
    )
    .is_true();
    assert_that!(processor.calls.in_flight()).is_equal_to(0);
}

#[test]
fn surface_created_again_after_a_delete_resolves_a_tree() {
    let mut processor = built(
        json!([{"id": "root", "component": "Text", "text": "a"}]),
        json!({}),
    );
    processor.dispose_surface("s");
    processor
        .handle(&message(
            json!({"version": V, "deleteSurface": {"surfaceId": "s"}}),
        ))
        .unwrap();
    processor
        .handle(&create(
            json!([{"id": "root", "component": "Text", "text": "a"}]),
            json!({}),
        ))
        .unwrap();
    assert_that!(processor.root("s").is_some()).is_true();
    processor.handle(&set("/n", json!(1))).unwrap();
}

#[test]
fn unknown_type_is_reported_once_across_refreshes() {
    let mut processor = built(
        json!([{"id": "root", "component": "Column", "children": ["w"]},
               {"id": "w", "component": "Widget"}]),
        json!({}),
    );
    let again = processor
        .handle(&update(json!([{"id": "w", "component": "Widget"}])))
        .unwrap();
    assert_that!(again.errors.is_empty()).is_true();
}

#[test]
fn write_that_changes_nothing_reports_no_path() {
    let mut processor = built(
        json!([{"id": "root", "component": "Text", "text": {"@path": "/n"}}]),
        json!({"n": 1}),
    );
    let same = processor.handle(&set("/n", json!(1))).unwrap();
    assert_that!(same.changes.paths.is_empty()).is_true();
    let other = processor.handle(&set("/n", json!(2))).unwrap();
    assert_that!(other.changes.paths.len()).is_equal_to(1);
    assert_that!(
        other
            .changes
            .nodes
            .iter()
            .any(|change| matches!(change, NodeChange::Updated { .. }))
    )
    .is_true();
}
