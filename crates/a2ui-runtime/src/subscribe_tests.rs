use serde_json::json;
use speculoos::prelude::*;

use super::*;

fn p(path: &str) -> Pointer {
    Pointer::parse(path).unwrap()
}

#[test]
fn notified_same_path_twice_lists_both_observers() {
    let mut model = DataModel::new(json!({"user": {"name": "Alice"}}));
    let mut watchers = Watchers::default();
    watchers.watch(1, p("/user/name"));
    watchers.watch(2, p("/user/name"));
    let write = model.set(&p("/user/name"), json!("Eve")).unwrap().unwrap();
    assert_that!(watchers.notified(&write, &model)).is_equal_to(vec![1, 2]);
}

#[test]
fn notified_unrelated_path_is_empty() {
    let mut model = DataModel::default();
    let mut watchers = Watchers::default();
    watchers.watch("b", p("/b"));
    let write = model.set(&p("/a"), json!(99)).unwrap().unwrap();
    assert_that!(watchers.notified(&write, &model)).is_empty();
}

#[test]
fn clear_removes_every_observer() {
    let mut model = DataModel::default();
    let mut watchers = Watchers::default();
    watchers.watch(1, Pointer::root());
    watchers.clear();
    let write = model.set(&p("/foo"), json!("bar")).unwrap().unwrap();
    assert_that!(watchers.notified(&write, &model)).is_empty();
}

#[test]
fn unwatch_removes_every_observer_of_the_key() {
    let mut model = DataModel::default();
    let mut watchers = Watchers::default();
    watchers.watch(1, p("/a"));
    watchers.watch(2, p("/a"));
    watchers.watch(1, p("/b"));
    watchers.unwatch(&1);
    let a = model.set(&p("/a"), json!(1)).unwrap().unwrap();
    assert_that!(watchers.notified(&a, &model)).is_equal_to(vec![2]);
    let b = model.set(&p("/b"), json!(1)).unwrap().unwrap();
    assert_that!(watchers.notified(&b, &model)).is_empty();
}

#[test]
fn unwatch_unknown_key_changes_nothing() {
    let mut model = DataModel::default();
    let mut watchers = Watchers::default();
    watchers.watch(1, p("/a"));
    watchers.unwatch(&9);
    let write = model.set(&p("/a"), json!(1)).unwrap().unwrap();
    assert_that!(watchers.notified(&write, &model)).is_equal_to(vec![1]);
}

#[test]
fn unwatch_then_watch_again_registers_anew() {
    let mut model = DataModel::default();
    let mut watchers = Watchers::default();
    watchers.watch(1, p("/a"));
    watchers.unwatch(&1);
    watchers.watch(1, p("/b"));
    let a = model.set(&p("/a"), json!(1)).unwrap().unwrap();
    assert_that!(watchers.notified(&a, &model)).is_empty();
    let b = model.set(&p("/b"), json!(1)).unwrap().unwrap();
    assert_that!(watchers.notified(&b, &model)).is_equal_to(vec![1]);
}

#[test]
fn candidates_lists_only_ancestors_descendants_and_the_path_itself() {
    let mut watchers = Watchers::default();
    watchers.watch("root", Pointer::root());
    watchers.watch("parent", p("/a"));
    watchers.watch("same", p("/a/b"));
    watchers.watch("child", p("/a/b/c"));
    watchers.watch("sibling", p("/a/x"));
    watchers.watch("cousin", p("/z/b"));
    watchers.watch("prefix-text", p("/a/bb"));
    assert_that!(watchers.candidates(&p("/a/b")))
        .is_equal_to(vec!["root", "parent", "same", "child"]);
}

#[test]
fn candidates_of_the_root_lists_every_observer() {
    let mut watchers = Watchers::default();
    watchers.watch(1, p("/a"));
    watchers.watch(2, p("/b/c"));
    watchers.watch(3, Pointer::root());
    assert_that!(watchers.candidates(&Pointer::root())).is_equal_to(vec![1, 2, 3]);
}

#[test]
fn notified_keeps_registration_order_across_paths() {
    let mut model = DataModel::new(json!({"a": {"b": 0}}));
    let mut watchers = Watchers::default();
    watchers.watch(1, p("/a/b"));
    watchers.watch(2, p("/a"));
    watchers.watch(3, p("/a/b"));
    let write = model.set(&p("/a/b"), json!(5)).unwrap().unwrap();
    assert_that!(watchers.notified(&write, &model)).is_equal_to(vec![1, 2, 3]);
}

#[test]
fn clear_then_watch_registers_anew() {
    let mut model = DataModel::default();
    let mut watchers = Watchers::default();
    watchers.watch(1, p("/a"));
    watchers.clear();
    watchers.watch(2, p("/a"));
    let write = model.set(&p("/a"), json!(1)).unwrap().unwrap();
    assert_that!(watchers.notified(&write, &model)).is_equal_to(vec![2]);
}
