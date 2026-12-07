use speculoos::prelude::*;

use super::*;
use crate::evaluate::AgentRequest;
use crate::node::{NodeIds, NodeState};
use crate::pointer::Pointer;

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
        accessibility: None,
        validation: None,
        items: Vec::new(),
    }
}

#[test]
fn tree_holds_the_nodes_it_is_given_under_its_root() {
    let mut ids = NodeIds::default();
    let held = node(&mut ids);
    let id = held.id;
    let mut tree = NodeTree::default();
    tree.commit(Delta {
        root: Some(id),
        held: vec![(held, Reads::default())],
        ..Delta::default()
    });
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
    let held = node(&mut ids);
    let id = held.id;
    let reads = Reads {
        paths: vec![Pointer::parse("/a").unwrap()],
        calls: vec![],
        ..Reads::default()
    };
    let mut tree = NodeTree::default();
    tree.commit(Delta {
        held: vec![(held, reads)],
        ..Delta::default()
    });
    assert_that!(tree.reads.candidates(&Pointer::parse("/a/b").unwrap())).is_equal_to(vec![id]);
}

#[test]
fn watch_finds_the_nodes_waiting_on_a_call() {
    let mut ids = NodeIds::default();
    let (first, second) = (node(&mut ids), node(&mut ids));
    let (first_id, second_id) = (first.id, second.id);
    let key = CallKey::of(&AgentRequest {
        catalog_id: "c".into(),
        name: "f".into(),
        args: serde_json::Map::new(),
    });
    let asking = Reads {
        paths: vec![],
        calls: vec![key.clone()],
        ..Reads::default()
    };
    let mut tree = NodeTree::default();
    tree.commit(Delta {
        held: vec![
            (first, asking),
            (
                second,
                Reads {
                    paths: vec![],
                    calls: vec![key.clone()],
                    ..Reads::default()
                },
            ),
        ],
        ..Delta::default()
    });
    assert_that!(tree.waiting_on(&key)).is_equal_to(vec![first_id, second_id]);
}

#[test]
fn shape_watch_ignores_a_write_below_an_item_and_hears_the_array_change() {
    use crate::data::DataModel;
    let mut ids = NodeIds::default();
    let held = node(&mut ids);
    let id = held.id;
    let reads = Reads {
        shapes: vec![Pointer::parse("/rows").unwrap()],
        ..Reads::default()
    };
    let mut tree = NodeTree::default();
    tree.commit(Delta {
        held: vec![(held, reads)],
        ..Delta::default()
    });
    let mut model = DataModel::new(serde_json::json!({"rows": [{"name": "a"}]}));
    let at = |path: &str| Pointer::parse(path).unwrap();

    let below = model
        .set(&at("/rows/0/name"), serde_json::json!("b"))
        .unwrap()
        .unwrap();
    assert_that!(tree.notified(&below, &model)).is_empty();

    let item = model
        .set(&at("/rows/1"), serde_json::json!({"name": "c"}))
        .unwrap()
        .unwrap();
    assert_that!(tree.notified(&item, &model)).is_equal_to(vec![id]);

    let array = model
        .set(&at("/rows"), serde_json::json!([]))
        .unwrap()
        .unwrap();
    assert_that!(tree.notified(&array, &model)).is_equal_to(vec![id]);
}
