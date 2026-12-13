//! Tabs on a live page: the selected tab's panel, the tab semantics, keys and an inert title.

use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, HtmlElement, KeyboardEvent, KeyboardEventInit};
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::page::{Mounted, text};

/// A Tabs `t` over three tabs titled by `titles`, each holding a Text `c0`..`c2`.
async fn three(titles: [&str; 3]) -> Mounted {
    let tabs: Vec<Value> = titles
        .iter()
        .enumerate()
        .map(|(index, title)| json!({"title": title, "child": format!("c{index}")}))
        .collect();
    Mounted::new(
        json!([{"id": "root", "component": "Column", "children": ["t"]},
               {"id": "t", "component": "Tabs", "tabs": tabs},
               text("c0", json!("Zero")), text("c1", json!("One")), text("c2", json!("Two"))]),
        json!({}),
    )
    .await
}

/// The tab buttons of `page`'s Tabs, in order.
fn tabs(page: &Mounted) -> Vec<HtmlElement> {
    let list = page.node("t").query_selector_all("[role=tab]").unwrap();
    (0..list.length())
        .filter_map(|index| list.item(index)?.dyn_into().ok())
        .collect()
}

fn panel(page: &Mounted) -> Element {
    page.node("t")
        .query_selector("[role=tabpanel]")
        .unwrap()
        .unwrap()
}

/// Presses `key` on `tab`, then lets the effects run; whether the key's default was prevented.
async fn press(tab: &HtmlElement, key: &str) -> bool {
    let init = KeyboardEventInit::new();
    init.set_key(key);
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event = KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init).unwrap();
    tab.dispatch_event(&event).unwrap();
    leptos::task::tick().await;
    event.default_prevented()
}

/// The index of the selected tab, checked against the roving `tabindex` and the panel's name.
fn selected(page: &Mounted) -> usize {
    let tabs = tabs(page);
    let chosen: Vec<usize> = tabs
        .iter()
        .enumerate()
        .filter(|(_, tab)| tab.get_attribute("aria-selected").as_deref() == Some("true"))
        .map(|(index, _)| index)
        .collect();
    assert_that!(chosen).has_length(1);
    let index = chosen[0];
    for (at, tab) in tabs.iter().enumerate() {
        let expected = if at == index { "0" } else { "-1" };
        assert_that!(tab.get_attribute("tabindex")).is_equal_to(Some(expected.to_owned()));
    }
    assert_that!(panel(page).get_attribute("aria-labelledby")).is_equal_to(Some(tabs[index].id()));
    index
}

fn active() -> Option<Element> {
    leptos::prelude::document().active_element()
}

#[wasm_bindgen_test]
async fn tabs_first_tab_is_selected_and_only_its_child_is_mounted() {
    let page = three(["A", "B", "C"]).await;

    assert_that!(selected(&page)).is_equal_to(0);
    assert_that!(page.has("[data-node=\"c0\"]")).is_true();
    assert_that!(page.has("[data-node=\"c1\"]")).is_false();
    let panel_id = panel(&page).id();
    for tab in tabs(&page) {
        assert_that!(tab.get_attribute("aria-controls")).is_equal_to(Some(panel_id.clone()));
    }
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn tabs_click_selects_the_tab_and_swaps_the_panel_child() {
    let page = three(["A", "B", "C"]).await;

    tabs(&page)[2].click();
    leptos::task::tick().await;

    assert_that!(selected(&page)).is_equal_to(2);
    assert_that!(page.has("[data-node=\"c0\"]")).is_false();
    assert_that!(page.node("c2").text_content()).is_equal_to(Some("Two".to_owned()));
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn tabs_arrow_keys_wrap_and_home_end_jump_moving_the_focus() {
    let page = three(["A", "B", "C"]).await;
    let all = tabs(&page);
    let step = |expected: usize| {
        assert_that!(selected(&page)).is_equal_to(expected);
        assert_that!(active()).is_equal_to(Some(all[expected].clone().unchecked_into()));
    };

    assert_that!(press(&all[0], "ArrowLeft").await).is_true();
    step(2);
    assert_that!(press(&all[2], "ArrowRight").await).is_true();
    step(0);
    assert_that!(press(&all[0], "End").await).is_true();
    step(2);
    assert_that!(press(&all[2], "Home").await).is_true();
    step(0);
    assert_that!(press(&all[0], "ArrowRight").await).is_true();
    step(1);
    assert_that!(page.has("[data-node=\"c1\"]")).is_true();
}

#[wasm_bindgen_test]
async fn tabs_shrunk_past_the_selection_selects_the_last_tab() {
    let page = three(["A", "B", "C"]).await;
    tabs(&page)[2].click();
    leptos::task::tick().await;

    // `c2` stays reachable: the runtime refuses an update that orphans a component.
    page.send(
        json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": [
        {"id": "root", "component": "Column", "children": ["t", "c2"]},
        {"id": "t", "component": "Tabs", "tabs": [
            {"title": "A", "child": "c0"}, {"title": "B", "child": "c1"}]}]}}),
    )
    .await;

    assert_that!(tabs(&page)).has_length(2);
    assert_that!(selected(&page)).is_equal_to(1);
    assert_that!(panel(&page).query_selector("[data-node=\"c1\"]").unwrap()).is_some();
    assert_that!(page.errors.borrow().clone()).is_empty();
}

#[wasm_bindgen_test]
async fn tabs_other_key_changes_nothing_and_keeps_its_default() {
    let page = three(["A", "B", "C"]).await;
    let init = KeyboardEventInit::new();
    init.set_key("Enter");
    init.set_bubbles(true);
    init.set_cancelable(true);
    let event = KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init).unwrap();

    tabs(&page)[0].dispatch_event(&event).unwrap();
    leptos::task::tick().await;

    assert_that!(event.default_prevented()).is_false();
    assert_that!(selected(&page)).is_equal_to(0);
}

#[wasm_bindgen_test]
async fn tabs_modified_arrow_keeps_its_default_and_the_selection() {
    let page = three(["A", "B", "C"]).await;
    let all = tabs(&page);

    for modifier in ["alt", "ctrl", "meta", "shift"] {
        let init = KeyboardEventInit::new();
        init.set_key("ArrowRight");
        init.set_bubbles(true);
        init.set_cancelable(true);
        match modifier {
            "alt" => init.set_alt_key(true),
            "ctrl" => init.set_ctrl_key(true),
            "meta" => init.set_meta_key(true),
            _ => init.set_shift_key(true),
        }
        let event = KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init).unwrap();

        all[0].dispatch_event(&event).unwrap();
        leptos::task::tick().await;

        assert_that!(event.default_prevented())
            .named(modifier)
            .is_false();
        assert_that!(selected(&page)).named(modifier).is_equal_to(0);
    }
}

#[wasm_bindgen_test]
async fn tabs_hostile_title_is_text() {
    let hostile = "<img src=x onerror=alert(1)>";
    let page = three([hostile, "B", "C"]).await;

    assert_that!(tabs(&page)[0].text_content()).is_equal_to(Some(hostile.to_owned()));
    assert_that!(page.has("img")).is_false();
}
