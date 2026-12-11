use a2ui_runtime::Prop;
use serde_json::json;
use speculoos::prelude::*;

use super::*;
use crate::ErrorKind;
use crate::test_support::{
    create, created, destroyed, drop_b, handle, processor, tree, updated, view_with, write_a,
};

#[test]
fn copy_changes_created_copies_each_node_view() {
    let mut processor = processor();
    let outcome = handle(&mut processor, create());

    let views = copy_changes(&processor, &outcome.changes.nodes).unwrap();

    assert_that!(views).has_length(3);
    for id in tree(&processor) {
        let view = NodeView::of(processor.node("s", id).unwrap());
        assert_that!(views).contains(ViewChange::Created(id, view));
    }
}

#[test]
fn copy_changes_updated_copies_only_the_named_props() {
    let mut processor = processor();
    handle(&mut processor, create());
    let outcome = handle(&mut processor, write_a("A2"));
    let a = tree(&processor)[1];

    let views = copy_changes(&processor, &outcome.changes.nodes).unwrap();

    let text = processor.node("s", a).unwrap().prop("text").cloned();
    let patch = ViewPatch {
        props: vec![("text".to_owned(), text)],
        ..ViewPatch::default()
    };
    assert_that!(views).is_equal_to(vec![ViewChange::Updated(a, patch)]);
}

#[test]
fn copy_changes_updated_carries_a_removed_prop_as_none() {
    let mut processor = processor();
    handle(&mut processor, create());
    let a = tree(&processor)[1];

    let views = copy_changes(&processor, &[updated(a, &["gone"])]).unwrap();

    let patch = ViewPatch {
        props: vec![("gone".to_owned(), None)],
        ..ViewPatch::default()
    };
    assert_that!(views).is_equal_to(vec![ViewChange::Updated(a, patch)]);
}

#[test]
fn copy_changes_destroyed_is_copied() {
    let mut processor = processor();
    handle(&mut processor, create());
    let b = tree(&processor)[2];
    let outcome = handle(&mut processor, drop_b());

    let views = copy_changes(&processor, &outcome.changes.nodes).unwrap();

    assert_that!(views).contains(ViewChange::Destroyed(b));
}

#[test]
fn copy_changes_created_then_destroyed_in_one_set_drops_both() {
    let mut processor = processor();
    handle(&mut processor, create());
    let b = tree(&processor)[2];
    handle(&mut processor, drop_b());

    let views = copy_changes(
        &processor,
        &[created(b), updated(b, &["text"]), destroyed(b)],
    );

    assert_that!(views).is_ok().is_empty();
}

#[test]
fn copy_changes_created_absent_without_destruction_is_missing_node() {
    let mut processor = processor();
    handle(&mut processor, create());
    let b = tree(&processor)[2];
    handle(&mut processor, drop_b());

    let error = copy_changes(&processor, &[created(b)]).unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::MissingNode);
}

#[test]
fn copy_changes_updated_absent_without_destruction_is_missing_node() {
    let mut processor = processor();
    handle(&mut processor, create());
    let b = tree(&processor)[2];
    handle(&mut processor, drop_b());

    let error = copy_changes(&processor, &[updated(b, &["text"])]).unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::MissingNode);
}

#[test]
fn copy_changes_updated_absent_then_destroyed_keeps_only_the_destruction() {
    let mut processor = processor();
    handle(&mut processor, create());
    let b = tree(&processor)[2];
    handle(&mut processor, drop_b());

    let views = copy_changes(&processor, &[updated(b, &["text"]), destroyed(b)]).unwrap();

    assert_that!(views).is_equal_to(vec![ViewChange::Destroyed(b)]);
}

#[test]
fn node_view_patch_sets_named_props_and_keeps_the_others() {
    let mut view = view_with(&[("x", 1), ("y", 2)]);

    view.patch(ViewPatch {
        props: vec![
            ("x".to_owned(), Some(Prop::Plain(json!(10)))),
            ("z".to_owned(), Some(Prop::Plain(json!(3)))),
        ],
        ..ViewPatch::default()
    });

    assert_that!(view.props).is_equal_to(view_with(&[("x", 10), ("y", 2), ("z", 3)]).props);
}

#[test]
fn node_view_patch_none_removes_the_prop() {
    let mut view = view_with(&[("x", 1), ("y", 2)]);

    view.patch(ViewPatch {
        props: vec![("x".to_owned(), None)],
        ..ViewPatch::default()
    });

    assert_that!(view.props).is_equal_to(view_with(&[("y", 2)]).props);
}

#[test]
fn node_view_patch_sets_only_the_flagged_parts() {
    let mut view = view_with(&[]);
    view.metadata = Some(json!({"m": 1}));

    view.patch(ViewPatch {
        accessibility: Some(None),
        validation: Some(None),
        ..ViewPatch::default()
    });

    assert_that!(view.metadata).is_equal_to(Some(json!({"m": 1})));
}

#[test]
fn node_view_patch_replaces_a_flagged_part() {
    let mut view = view_with(&[]);
    view.metadata = Some(json!({"m": 1}));

    view.patch(ViewPatch {
        metadata: Some(None),
        ..ViewPatch::default()
    });

    assert_that!(view.metadata).is_none();
}
