//! List on a live page: its list roles, its direction, and the identity of its items as a
//! template's data grows, shrinks and reorders.

use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::Element;
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::page::{Mounted, computed, text};
use crate::support::executor::nodes;

/// A List repeating a Text that reads its item's index and name, over `/items`.
fn repeater() -> Value {
    json!([
        {"id": "root", "component": "List",
         "children": {"componentId": "row", "path": "/items"}},
        text("row", json!({"@call": "formatString",
                            "args": {"value": "${@index()}: ${name}"}})),
    ])
}

fn items(names: &[&str]) -> Value {
    names.iter().map(|name| json!({ "name": name })).collect()
}

/// The elements of the list's rendered items, in order.
fn rows(page: &Mounted) -> Vec<Element> {
    let list = page
        .node("root")
        .query_selector_all("li > [data-node]")
        .unwrap();
    (0..list.length())
        .map(|index| list.item(index).unwrap().dyn_into::<Element>().unwrap())
        .collect()
}

fn texts(rows: &[Element]) -> Vec<String> {
    rows.iter()
        .map(|row| row.text_content().unwrap_or_default())
        .collect()
}

async fn set_items(page: &Mounted, names: &[&str]) {
    page.send(json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/items", "value": items(names)}}))
        .await;
}

#[wasm_bindgen_test]
async fn list_is_a_ul_of_li_with_explicit_list_roles() {
    let page = Mounted::new(
        json!([
            {"id": "root", "component": "List", "children": ["a", "b"]},
            text("a", json!("A")),
            text("b", json!("B")),
        ]),
        json!({}),
    )
    .await;

    let list = page.node("root");
    assert_that!(list.tag_name()).is_equal_to("UL".to_owned());
    assert_that!(list.class_name()).is_equal_to("a2ui-list".to_owned());
    assert_that!(list.get_attribute("role")).is_equal_to(Some("list".to_owned()));
    let items = list.children();
    assert_that!(items.length()).is_equal_to(2);
    for index in 0..items.length() {
        let item = items.item(index).unwrap();
        assert_that!(item.tag_name()).is_equal_to("LI".to_owned());
        assert_that!(item.get_attribute("role")).is_equal_to(Some("listitem".to_owned()));
    }
    assert_that!(texts(&rows(&page))).is_equal_to(vec!["A".to_owned(), "B".to_owned()]);
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn list_template_keeps_each_position_s_element_as_items_come_and_go() {
    let page = Mounted::new(repeater(), json!({"items": items(&["Alpha", "Beta"])})).await;
    let first = rows(&page);
    assert_that!(texts(&first)).is_equal_to(vec!["0: Alpha".to_owned(), "1: Beta".to_owned()]);

    set_items(&page, &["Alpha", "Gamma", "Beta"]).await;
    let grown = rows(&page);
    assert_that!(texts(&grown)).is_equal_to(vec![
        "0: Alpha".to_owned(),
        "1: Gamma".to_owned(),
        "2: Beta".to_owned(),
    ]);
    // Position identity: Gamma takes Beta's old element, Beta gets a new one.
    assert_that!(grown[0].is_same_node(Some(&first[0]))).is_true();
    assert_that!(grown[1].is_same_node(Some(&first[1]))).is_true();
    assert_that!(first.iter().any(|old| old.is_same_node(Some(&grown[2])))).is_false();

    set_items(&page, &["Beta"]).await;
    let shrunk = rows(&page);
    assert_that!(texts(&shrunk)).is_equal_to(vec!["0: Beta".to_owned()]);
    // Deleting Alpha hands its position's element to Beta's data.
    assert_that!(shrunk[0].is_same_node(Some(&first[0]))).is_true();
    assert_that!(page.node("root").children().length()).is_equal_to(1);
    assert_that!(*page.errors.borrow()).is_empty();
}

#[wasm_bindgen_test]
async fn list_template_reorder_keeps_every_element_and_moves_the_data() {
    let page = Mounted::new(
        repeater(),
        json!({"items": items(&["Alpha", "Beta", "Gamma"])}),
    )
    .await;
    let first = rows(&page);
    let lis = page.node("root").children();
    let first_lis: Vec<_> = (0..lis.length()).map(|i| lis.item(i).unwrap()).collect();

    set_items(&page, &["Gamma", "Alpha", "Beta"]).await;

    let moved = rows(&page);
    assert_that!(texts(&moved)).is_equal_to(vec![
        "0: Gamma".to_owned(),
        "1: Alpha".to_owned(),
        "2: Beta".to_owned(),
    ]);
    let lis = page.node("root").children();
    assert_that!(lis.length()).is_equal_to(3);
    for index in 0..3 {
        assert_that!(moved[index].is_same_node(Some(&first[index]))).is_true();
        let li = lis.item(u32::try_from(index).unwrap()).unwrap();
        assert_that!(li.is_same_node(Some(&first_lis[index]))).is_true();
    }
    assert_that!(*page.errors.borrow()).is_empty();
}

#[wasm_bindgen_test]
async fn list_direction_lays_its_items_out_and_defaults_to_vertical() {
    a2ui_leptos::inject_structural_css(None).unwrap();
    let page = Mounted::new(
        json!([
            {"id": "root", "component": "Column", "children": ["h", "v"]},
            {"id": "h", "component": "List", "children": ["a"], "direction": "horizontal"},
            {"id": "v", "component": "List", "children": ["b"]},
            text("a", json!("A")),
            text("b", json!("B")),
        ]),
        json!({}),
    )
    .await;

    let (horizontal, vertical) = (page.node("h"), page.node("v"));
    assert_that!(horizontal.get_attribute("data-direction"))
        .is_equal_to(Some("horizontal".to_owned()));
    assert_that!(computed(&horizontal, "flex-direction")).is_equal_to("row".to_owned());
    assert_that!(vertical.get_attribute("data-direction")).is_equal_to(Some("vertical".to_owned()));
    assert_that!(computed(&vertical, "flex-direction")).is_equal_to("column".to_owned());
    assert_that!(computed(&vertical, "list-style-type")).is_equal_to("none".to_owned());
}

#[wasm_bindgen_test]
async fn conformance_ids_name_a_repeated_item_by_its_path_only() {
    let page = Mounted::new(repeater(), json!({"items": items(&["Alpha", "Beta"])})).await;

    let named = nodes(&page.parent);

    assert_that!(named.contains_key("row")).is_false();
    assert_that!(
        named
            .get("root")
            .unwrap()
            .is_same_node(Some(&page.node("root")))
    )
    .is_true();
    let second = &rows(&page)[1];
    assert_that!(
        named
            .get("root/children/1")
            .unwrap()
            .is_same_node(Some(second))
    )
    .is_true();
}
