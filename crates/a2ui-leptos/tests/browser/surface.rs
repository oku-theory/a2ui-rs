//! The whole basic catalog on one live page: every component renders, none falls back, and the
//! surface is accessible. It is the smoke test that stands in for a gallery (decision 149).

use std::collections::BTreeSet;

use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::page::{Mounted, text};

/// The component names the basic catalog declares.
fn catalog_components() -> BTreeSet<String> {
    let catalog: Value =
        serde_json::from_str(include_str!("../../../a2ui-catalog-basic/catalog.json")).unwrap();
    catalog["components"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

/// One node of every basic component, each reachable from `root`, on a data model they bind.
fn every_component() -> (Value, Value) {
    let components = json!([
        {"id": "root", "component": "Column", "children": ["row", "card", "list", "tabs",
            "modal", "divider"]},
        {"id": "row", "component": "Row", "children": ["title", "icon", "button"]},
        text("title", json!("Title")),
        {"id": "icon", "component": "Icon", "name": "check",
            "accessibility": {"label": "Done"}},
        {"id": "button", "component": "Button", "child": "go",
            "action": {"event": {"name": "go"}}},
        text("go", json!("Go")),
        {"id": "card", "component": "Card", "child": "fields"},
        {"id": "fields", "component": "Column", "children": ["name", "volume", "when",
            "agree", "pick"]},
        {"id": "name", "component": "TextField", "label": "Name",
            "value": {"@path": "/name"}},
        {"id": "volume", "component": "Slider", "label": "Volume",
            "value": {"@path": "/volume"}, "max": 10},
        {"id": "when", "component": "DateTimeInput", "label": "When",
            "value": {"@path": "/when"}, "enableDate": true},
        {"id": "agree", "component": "CheckBox", "label": "Agree",
            "value": {"@path": "/agree"}},
        {"id": "pick", "component": "ChoicePicker", "label": "Pick",
            "value": {"@path": "/pick"},
            "options": [{"label": "A", "value": "a"}, {"label": "B", "value": "b"}]},
        {"id": "list", "component": "List", "children": ["image", "video", "audio"]},
        {"id": "image", "component": "Image", "url": "https://example.com/a.png",
            "description": "A picture"},
        {"id": "video", "component": "Video", "url": "https://example.com/a.mp4",
            "accessibility": {"label": "A film"}},
        {"id": "audio", "component": "AudioPlayer", "url": "https://example.com/a.mp3",
            "description": "A song"},
        {"id": "tabs", "component": "Tabs", "tabs": [
            {"title": "One", "child": "one"}, {"title": "Two", "child": "two"}]},
        text("one", json!("First")),
        text("two", json!("Second")),
        {"id": "modal", "component": "Modal", "trigger": "open", "content": "inside"},
        {"id": "open", "component": "Button", "child": "openLabel",
            "action": {"event": {"name": "opened"}}},
        text("openLabel", json!("Open")),
        text("inside", json!("Inside")),
        {"id": "divider", "component": "Divider"},
    ]);
    let data = json!({"name": "", "volume": 3, "when": null, "agree": false, "pick": []});
    (components, data)
}

#[wasm_bindgen_test]
async fn surface_of_every_basic_component_renders_each_without_fallback() {
    let (components, data) = every_component();
    let page = Mounted::new(components, data).await;

    let nodes = page.parent.query_selector_all("[data-node]").unwrap();
    let mut rendered = BTreeSet::new();
    for index in 0..nodes.length() {
        let node: leptos::web_sys::Element =
            leptos::wasm_bindgen::JsCast::unchecked_into(nodes.item(index).unwrap());
        let id = node.get_attribute("data-node").unwrap();
        assert_that!(node.get_attribute("data-state"))
            .named(&id)
            .is_equal_to(Some("resolved".to_owned()));
        rendered.insert(node.get_attribute("data-component").unwrap());
    }
    assert_that!(rendered).is_equal_to(catalog_components());
    assert_that!(page.has("[data-state='unknown-icon'], [data-state='blocked-url']")).is_false();
    assert_that!(page.errors.borrow().clone()).is_empty();
    page.assert_accessible();
}
