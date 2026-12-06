use speculoos::prelude::*;

use super::*;
use crate::evaluate::AgentRequest;
use crate::node::{NodeIds, NodeState};

fn node(ids: &mut NodeIds) -> Node {
    Node {
        id: ids.next(),
        component_id: "c".to_owned(),
        instance_id: "c".to_owned(),
        kind: None,
        state: NodeState::Pending,
        data_path: Pointer::root(),
        props: Vec::new(),
        metadata: None,
        validation: None,
    }
}

#[test]
fn tree_holds_the_nodes_it_is_given_under_its_root() {
    let mut ids = NodeIds::default();
    let held = node(&mut ids);
    let id = held.id;
    let mut tree = NodeTree::default();
    tree.insert(held);
    tree.set_root(Some(id));
    assert_that!(tree.root()).is_equal_to(Some(id));
    assert_that!(tree.node(id).map(|node| node.id)).is_equal_to(Some(id));
}

#[test]
fn tree_without_a_root_has_none() {
    assert_that!(NodeTree::default().root()).is_none();
}

#[test]
fn watch_finds_the_nodes_of_a_written_path() {
    let mut ids = NodeIds::default();
    let id = ids.next();
    let mut tree = NodeTree::default();
    tree.watch(id, vec![Pointer::parse("/a").unwrap()], vec![]);
    assert_that!(tree.reads.candidates(&Pointer::parse("/a/b").unwrap())).is_equal_to(vec![id]);
}

#[test]
fn watch_finds_the_nodes_waiting_on_a_call() {
    let mut ids = NodeIds::default();
    let (first, second) = (ids.next(), ids.next());
    let key = CallKey::of(&AgentRequest {
        catalog_id: "c".into(),
        name: "f".into(),
        args: serde_json::Map::new(),
    });
    let mut tree = NodeTree::default();
    tree.watch(first, vec![], vec![key.clone()]);
    tree.watch(second, vec![], vec![key.clone()]);
    assert_that!(tree.waiting_on(&key)).is_equal_to(vec![first, second]);
}
