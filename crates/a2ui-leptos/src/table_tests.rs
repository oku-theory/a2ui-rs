use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use a2ui_runtime::{NodeId, Prop};
use leptos::prelude::{Get, Owner};
use leptos::reactive::effect::ImmediateEffect;
use serde_json::json;
use speculoos::prelude::*;

use super::*;
use crate::ErrorKind;
use crate::test_support::{create, handle, processor, tree, view_with};
use crate::view::ViewPatch;

/// A store backed by a plain map.
#[derive(Default)]
struct MapStore(HashMap<NodeId, NodeView>);

impl SignalStore for MapStore {
    fn get(&self, node: NodeId) -> Option<NodeView> {
        self.0.get(&node).cloned()
    }

    fn insert(&mut self, node: NodeId, view: NodeView) {
        self.0.insert(node, view);
    }

    fn set(&mut self, node: NodeId, view: NodeView) -> bool {
        self.0.insert(node, view).is_some()
    }

    fn remove(&mut self, node: NodeId) -> bool {
        self.0.remove(&node).is_some()
    }
}

/// Three node ids the processor made: a column and its two texts.
fn ids() -> [NodeId; 3] {
    let mut processor = processor();
    handle(&mut processor, create());
    let ids = tree(&processor);
    [ids[0], ids[1], ids[2]]
}

fn set_x(node: NodeId, value: i64) -> ViewChange {
    ViewChange::Updated(
        node,
        ViewPatch {
            props: vec![("x".to_owned(), Some(Prop::Plain(json!(value))))],
            ..ViewPatch::default()
        },
    )
}

#[test]
fn apply_changes_created_inserts_the_view() {
    let [a, b, _] = ids();
    let mut store = MapStore::default();

    apply_changes(
        vec![
            ViewChange::Created(a, view_with(&[("x", 1)])),
            ViewChange::Created(b, view_with(&[("x", 2)])),
        ],
        &mut store,
    )
    .unwrap();

    assert_that!(store.get(a)).is_equal_to(Some(view_with(&[("x", 1)])));
    assert_that!(store.get(b)).is_equal_to(Some(view_with(&[("x", 2)])));
}

#[test]
fn apply_changes_updated_sets_only_the_named_props() {
    let [a, b, _] = ids();
    let mut store = MapStore::default();
    store.insert(a, view_with(&[("x", 1), ("y", 2)]));
    store.insert(b, view_with(&[("x", 5)]));

    apply_changes(vec![set_x(a, 9)], &mut store).unwrap();

    assert_that!(store.get(a)).is_equal_to(Some(view_with(&[("x", 9), ("y", 2)])));
    assert_that!(store.get(b)).is_equal_to(Some(view_with(&[("x", 5)])));
}

#[test]
fn apply_changes_destroyed_removes_and_never_resurrects() {
    let [a, _, _] = ids();
    let mut store = MapStore::default();
    store.insert(a, view_with(&[("x", 1)]));

    let error = apply_changes(vec![ViewChange::Destroyed(a), set_x(a, 2)], &mut store).unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::UnknownNode);
    assert_that!(store.get(a)).is_none();
}

#[test]
fn apply_changes_updated_unknown_node_is_unknown_node() {
    let [a, _, _] = ids();
    let mut store = MapStore::default();

    let error = apply_changes(vec![set_x(a, 1)], &mut store).unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::UnknownNode);
    assert_that!(store.0).is_empty();
}

#[test]
fn apply_changes_destroyed_unknown_node_is_unknown_node() {
    let [a, _, _] = ids();
    let mut store = MapStore::default();

    let error = apply_changes(vec![ViewChange::Destroyed(a)], &mut store).unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::UnknownNode);
}

#[test]
fn apply_changes_created_twice_is_duplicate_node() {
    let [a, _, _] = ids();
    let mut store = MapStore::default();
    store.insert(a, view_with(&[("x", 1)]));

    let error = apply_changes(
        vec![ViewChange::Created(a, view_with(&[("x", 2)]))],
        &mut store,
    )
    .unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::DuplicateNode);
    assert_that!(store.get(a)).is_equal_to(Some(view_with(&[("x", 1)])));
}

#[test]
fn node_table_apply_runs_an_immediate_effect_once_per_change_set() {
    let owner = Owner::new();
    owner.with(|| {
        let [a, b, _] = ids();
        let table = RefCell::new(NodeTable::new(Owner::current().unwrap()));
        NodeTable::apply(
            &table,
            vec![
                ViewChange::Created(a, view_with(&[("x", 1)])),
                ViewChange::Created(b, view_with(&[("x", 1)])),
            ],
        )
        .unwrap();
        let (sa, sb) = (
            table.borrow().signal(a).unwrap(),
            table.borrow().signal(b).unwrap(),
        );
        let runs = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&runs);
        let _effect = ImmediateEffect::new(move || {
            sa.get();
            sb.get();
            counted.fetch_add(1, Ordering::SeqCst);
        });

        NodeTable::apply(&table, vec![set_x(a, 2), set_x(b, 2)]).unwrap();

        assert_that!(runs.load(Ordering::SeqCst)).is_equal_to(2);
        assert_that!(sa.get().prop("x")).is_equal_to(Some(&Prop::Plain(json!(2))));
    });
}

#[test]
fn node_table_destroyed_disposes_the_signal() {
    let owner = Owner::new();
    owner.with(|| {
        let [a, _, _] = ids();
        let table = RefCell::new(NodeTable::new(Owner::current().unwrap()));
        NodeTable::apply(&table, vec![ViewChange::Created(a, view_with(&[("x", 1)]))]).unwrap();
        let signal = table.borrow().signal(a).unwrap();

        NodeTable::apply(&table, vec![ViewChange::Destroyed(a)]).unwrap();

        assert_that!(signal.try_get_untracked()).is_none();
        assert_that!(table.borrow().signal(a)).is_none();
        assert_that!(table.borrow().len()).is_equal_to(0);
    });
}

#[test]
fn node_table_signals_outlive_the_owner_current_at_apply() {
    let owner = Owner::new();
    owner.with(|| {
        let [a, _, _] = ids();
        let table = RefCell::new(NodeTable::new(Owner::current().unwrap()));
        let child = Owner::current().unwrap().child();
        child.with(|| {
            NodeTable::apply(&table, vec![ViewChange::Created(a, view_with(&[("x", 1)]))]).unwrap();
        });

        child.cleanup();

        assert_that!(table.borrow().signal(a).unwrap().try_get_untracked()).is_some();
        assert_that!(NodeTable::apply(&table, vec![set_x(a, 2)])).is_ok();
    });
}

/// A store that still reads a node but has lost it by the time it is set.
struct LostOnSet(MapStore);

impl SignalStore for LostOnSet {
    fn get(&self, node: NodeId) -> Option<NodeView> {
        self.0.get(node)
    }

    fn insert(&mut self, node: NodeId, view: NodeView) {
        self.0.insert(node, view);
    }

    fn set(&mut self, _node: NodeId, _view: NodeView) -> bool {
        false
    }

    fn remove(&mut self, node: NodeId) -> bool {
        self.0.remove(node)
    }
}

#[test]
fn apply_changes_updated_node_lost_on_set_is_unknown_node() {
    let [a, _, _] = ids();
    let mut store = LostOnSet(MapStore::default());
    store.insert(a, view_with(&[("x", 1)]));

    let error = apply_changes(vec![set_x(a, 2)], &mut store).unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::UnknownNode);
}
