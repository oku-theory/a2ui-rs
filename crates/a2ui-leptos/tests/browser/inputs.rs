//! TextField and Slider on a live page: two-way binding, focus and caret across
//! the echo, IME composition, labels, and inert markup.

use leptos::prelude::document;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{
    Element, Event, EventInit, HtmlElement, HtmlInputElement, HtmlTextAreaElement, InputEvent,
    InputEventInit,
};
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::page::{Mounted, text};

/// A TextField bound to `/name` beside a Text reading it.
async fn field(extra: Value) -> Mounted {
    let mut input = json!({"id": "name", "component": "TextField", "label": "Name",
                           "value": {"@path": "/name"}});
    if let (Some(input), Some(extra)) = (input.as_object_mut(), extra.as_object()) {
        input.extend(extra.clone());
    }
    Mounted::new(
        json!([
            {"id": "root", "component": "Column", "children": ["name", "echo"]},
            input,
            text("echo", json!({"@path": "/name"})),
        ]),
        json!({"name": "Ada"}),
    )
    .await
}

/// The control inside node `id`.
pub(crate) fn control(page: &Mounted, id: &str) -> HtmlElement {
    page.node(id)
        .query_selector("input, textarea")
        .unwrap()
        .unwrap_or_else(|| panic!("no control in `{id}`"))
        .unchecked_into()
}

pub(crate) fn input(page: &Mounted, id: &str) -> HtmlInputElement {
    control(page, id).unchecked_into()
}

/// Types `value` into `control` as the browser reports it: the value set, then `input`.
pub(crate) async fn type_in(control: &HtmlElement, value: &str, composing: bool) {
    if let Some(input) = control.dyn_ref::<HtmlInputElement>() {
        input.set_value(value);
    } else if let Some(area) = control.dyn_ref::<HtmlTextAreaElement>() {
        area.set_value(value);
    }
    let init = InputEventInit::new();
    init.set_bubbles(true);
    init.set_is_composing(composing);
    let event = InputEvent::new_with_event_init_dict("input", &init).unwrap();
    control.dispatch_event(&event).unwrap();
    leptos::task::tick().await;
}

/// The `label` elements under `element`.
fn labels(element: &Element) -> u32 {
    element.query_selector_all("label").unwrap().length()
}

pub(crate) fn model(page: &Mounted, key: &str) -> Value {
    page.host.data_model("s").unwrap()[key].clone()
}

#[wasm_bindgen_test]
async fn text_field_input_writes_the_model_and_updates_dependents() {
    let page = field(json!({})).await;
    let control = input(&page, "name");
    assert_that!(control.value()).is_equal_to("Ada".to_owned());

    type_in(&control, "Grace", false).await;

    assert_that!(model(&page, "name")).is_equal_to(json!("Grace"));
    assert_that!(page.node("echo").text_content()).is_equal_to(Some("Grace".to_owned()));
    assert_that!(*page.errors.borrow()).is_empty();
}

#[wasm_bindgen_test]
async fn text_field_shows_a_model_change_and_keeps_focus_and_caret_across_its_own_echo() {
    let page = field(json!({})).await;
    let control = input(&page, "name");
    control.focus().unwrap();
    control.set_value("Adxa");
    control.set_selection_range(3, 3).unwrap();
    type_in(&control, "Adxa", false).await;

    let active = document().active_element().unwrap();
    assert_that!(active.is_same_node(Some(&control))).is_true();
    assert_that!(control.selection_start().unwrap()).is_equal_to(Some(3));
    assert_that!(control.value()).is_equal_to("Adxa".to_owned());

    page.send(json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/name", "value": "Lin"}}))
        .await;
    assert_that!(control.value()).is_equal_to("Lin".to_owned());
}

#[wasm_bindgen_test]
async fn text_field_defers_the_write_while_an_ime_composes() {
    let page = field(json!({})).await;
    let control = input(&page, "name");

    type_in(&control, "Adaか", true).await;
    assert_that!(model(&page, "name")).is_equal_to(json!("Ada"));
    assert_that!(control.value()).is_equal_to("Adaか".to_owned());

    let init = EventInit::new();
    init.set_bubbles(true);
    let end = Event::new_with_event_init_dict("compositionend", &init).unwrap();
    control.dispatch_event(&end).unwrap();
    leptos::task::tick().await;
    assert_that!(model(&page, "name")).is_equal_to(json!("Adaか"));
}

#[wasm_bindgen_test]
async fn text_field_is_named_by_its_label_and_keeps_markup_inert() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "TextField", "label": "<b>Name</b>",
                "placeholder": "<i>who</i>", "value": {"@path": "/v"}}]),
        json!({"v": "<img src=x onerror=alert(1)>"}),
    )
    .await;
    let control = input(&page, "root");
    let label = page.node("root").query_selector("label").unwrap().unwrap();

    assert_that!(label.get_attribute("for")).is_equal_to(Some(control.id()));
    assert_that!(control.id().starts_with("a2ui-")).is_true();
    assert_that!(label.text_content()).is_equal_to(Some("<b>Name</b>".to_owned()));
    assert_that!(control.value()).is_equal_to("<img src=x onerror=alert(1)>".to_owned());
    assert_that!(control.placeholder()).is_equal_to("<i>who</i>".to_owned());
    assert_that!(page.has("b, i, img")).is_false();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn text_field_variant_picks_the_control() {
    let page = Mounted::new(
        json!([
            {"id": "root", "component": "Column", "children": ["s", "l", "n", "o"]},
            {"id": "s", "component": "TextField", "label": "S", "value": "a"},
            {"id": "l", "component": "TextField", "label": "L", "value": "a", "variant": "longText"},
            {"id": "n", "component": "TextField", "label": "N", "value": "1", "variant": "number"},
            {"id": "o", "component": "TextField", "label": "O", "value": "a", "variant": "obscured"},
        ]),
        json!({}),
    )
    .await;

    let kind = |id: &str| {
        let control = control(&page, id);
        (control.tag_name(), control.get_attribute("type"))
    };
    let input = |kind: &str| ("INPUT".to_owned(), Some(kind.to_owned()));
    assert_that!(kind("s")).is_equal_to(input("text"));
    assert_that!(kind("l")).is_equal_to(("TEXTAREA".to_owned(), None));
    assert_that!(kind("n")).is_equal_to(input("number"));
    assert_that!(kind("o")).is_equal_to(input("password"));
}

#[wasm_bindgen_test]
async fn text_field_long_text_writes_from_its_textarea() {
    let page = field(json!({"variant": "longText"})).await;
    let area = control(&page, "name");

    type_in(&area, "line one\nline two", false).await;

    assert_that!(model(&page, "name")).is_equal_to(json!("line one\nline two"));

    page.send(json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/name", "value": "Grace"}}))
        .await;

    let area: HtmlTextAreaElement = control(&page, "name").unchecked_into();
    assert_that!(area.value()).is_equal_to("Grace".to_owned());
}

#[wasm_bindgen_test]
async fn text_field_with_a_literal_value_edits_locally_and_writes_nothing() {
    let page = field(json!({"value": "fixed"})).await;

    type_in(&control(&page, "name"), "edited", false).await;

    assert_that!(input(&page, "name").value()).is_equal_to("edited".to_owned());
    assert_that!(model(&page, "name")).is_equal_to(json!("Ada"));
    assert_that!(*page.errors.borrow()).is_empty();
}

#[wasm_bindgen_test]
async fn text_field_write_the_runtime_refuses_is_reported_and_changes_nothing() {
    // `/name` is a string, so nothing can be written below it.
    let page = Mounted::new(
        json!([{"id": "root", "component": "TextField", "label": "First",
                "value": {"@path": "/name/first"}}]),
        json!({"name": "Ada"}),
    )
    .await;

    type_in(&control(&page, "root"), "Grace", false).await;

    assert_that!(model(&page, "name")).is_equal_to(json!("Ada"));
    // The control goes back to what the model holds at that path: nothing.
    assert_that!(input(&page, "root").value()).is_equal_to(String::new());
    let errors = page.errors.borrow();
    assert_that!(errors.len()).is_equal_to(1);
    assert_that!(errors[0]).contains("TraversePrimitive");
}

#[wasm_bindgen_test]
async fn slider_binds_a_number_with_its_range_steps_and_value_text() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Slider", "label": "Volume", "min": 10,
                "max": 50, "steps": 4, "value": {"@path": "/vol"}}]),
        json!({"vol": 20}),
    )
    .await;
    let control = input(&page, "root");
    assert_that!(control.type_()).is_equal_to("range".to_owned());
    assert_that!(control.min()).is_equal_to("10".to_owned());
    assert_that!(control.max()).is_equal_to("50".to_owned());
    assert_that!(control.step()).is_equal_to("10".to_owned());
    assert_that!(control.value()).is_equal_to("20".to_owned());
    assert_that!(control.get_attribute("aria-valuetext")).is_equal_to(Some("20".to_owned()));

    type_in(&control.clone().unchecked_into(), "40", false).await;

    assert_that!(model(&page, "vol")).is_equal_to(json!(40));
    assert_that!(control.get_attribute("aria-valuetext")).is_equal_to(Some("40".to_owned()));
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn slider_without_steps_is_continuous_and_writes_a_fraction() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Slider", "label": "Level", "max": 1,
                "value": {"@path": "/level"}}]),
        json!({"level": 0}),
    )
    .await;
    let control = input(&page, "root");
    assert_that!(control.min()).is_equal_to("0".to_owned());
    assert_that!(control.step()).is_equal_to("any".to_owned());

    type_in(&control.clone().unchecked_into(), "0.25", false).await;

    assert_that!(model(&page, "level")).is_equal_to(json!(0.25));
}

#[wasm_bindgen_test]
async fn slider_without_a_label_renders_no_empty_label() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Slider", "max": 5, "value": 1}]),
        json!({}),
    )
    .await;

    assert_that!(labels(&page.node("root"))).is_equal_to(0);
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn slider_without_a_label_is_named_by_its_accessibility_label() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Slider", "max": 5, "value": 1,
                "accessibility": {"label": "Rating"}}]),
        json!({}),
    )
    .await;

    let control = input(&page, "root");
    assert_that!(labels(&page.node("root"))).is_equal_to(0);
    assert_that!(control.get_attribute("aria-label")).is_equal_to(Some("Rating".to_owned()));
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn text_field_accessibility_label_wins_and_its_description_describes_the_control() {
    let page =
        field(json!({"accessibility": {"label": "Full name", "description": "As on ID"}})).await;
    let control = input(&page, "name");

    assert_that!(control.get_attribute("aria-label")).is_equal_to(Some("Full name".to_owned()));
    let described = control.get_attribute("aria-describedby").unwrap();
    let description = document().get_element_by_id(&described).unwrap();
    assert_that!(description.text_content()).is_equal_to(Some("As on ID".to_owned()));
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn text_field_without_accessibility_has_no_aria_name_or_description() {
    let page = field(json!({})).await;
    let control = input(&page, "name");

    assert_that!(control.has_attribute("aria-label")).is_false();
    assert_that!(control.has_attribute("aria-describedby")).is_false();
}

#[wasm_bindgen_test]
async fn slider_value_text_says_where_the_browser_clamped_the_value() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Slider", "label": "Volume", "max": 100,
                "value": {"@path": "/vol"}}]),
        json!({"vol": 150}),
    )
    .await;
    let control = input(&page, "root");

    assert_that!(control.value()).is_equal_to("100".to_owned());
    assert_that!(control.get_attribute("aria-valuetext")).is_equal_to(Some("100".to_owned()));
}

#[wasm_bindgen_test]
async fn slider_shows_the_model_again_when_its_range_grows_back() {
    let slider = |max: i64| {
        json!({"id": "root", "component": "Slider", "label": "Volume", "max": max,
               "value": {"@path": "/vol"}})
    };
    let page = Mounted::new(json!([slider(100)]), json!({"vol": 50})).await;
    let control = input(&page, "root");
    let update = |max: i64| {
        json!({"version": "1.0", "updateComponents": {"surfaceId": "s",
               "components": [slider(max)]}})
    };

    page.send(update(10)).await;
    assert_that!(control.value()).is_equal_to("10".to_owned());
    page.send(update(100)).await;

    assert_that!(input(&page, "root").is_same_node(Some(&control))).is_true();
    assert_that!(control.value()).is_equal_to("50".to_owned());
    assert_that!(control.get_attribute("aria-valuetext")).is_equal_to(Some("50".to_owned()));
}

#[wasm_bindgen_test]
async fn slider_with_a_literal_value_moves_its_value_text_with_the_thumb() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Slider", "label": "Level", "max": 10, "value": 2}]),
        json!({}),
    )
    .await;
    let control = input(&page, "root");

    type_in(&control.clone().unchecked_into(), "7", false).await;

    assert_that!(control.get_attribute("aria-valuetext")).is_equal_to(Some("7".to_owned()));
    assert_that!(*page.errors.borrow()).is_empty();
}

/// Dispatches a bubbling composition event of type `kind` on `control`.
async fn composition(control: &HtmlElement, kind: &str) {
    let init = EventInit::new();
    init.set_bubbles(true);
    let event = Event::new_with_event_init_dict(kind, &init).unwrap();
    control.dispatch_event(&event).unwrap();
    leptos::task::tick().await;
}

#[wasm_bindgen_test]
async fn text_field_keeps_an_ime_composition_through_a_model_update() {
    let page = field(json!({})).await;
    let control = control(&page, "name");
    composition(&control, "compositionstart").await;
    type_in(&control, "Adaか", true).await;

    page.send(json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/name", "value": "Lin"}}))
        .await;
    assert_that!(input(&page, "name").value()).is_equal_to("Adaか".to_owned());

    composition(&control, "compositionend").await;
    assert_that!(model(&page, "name")).is_equal_to(json!("Adaか"));
    assert_that!(input(&page, "name").value()).is_equal_to("Adaか".to_owned());

    page.send(json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/name", "value": "Lin"}}))
        .await;
    assert_that!(input(&page, "name").value()).is_equal_to("Lin".to_owned());
}

#[wasm_bindgen_test]
async fn text_field_swapped_mid_composition_shows_the_model_on_its_new_control() {
    let page = field(json!({})).await;
    composition(&control(&page, "name"), "compositionstart").await;

    page.send(
        json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": [
        {"id": "name", "component": "TextField", "label": "Name", "variant": "longText",
         "value": {"@path": "/name"}}]}}),
    )
    .await;
    page.send(json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/name", "value": "Lin"}}))
        .await;

    let area: HtmlTextAreaElement = control(&page, "name").unchecked_into();
    assert_that!(area.value()).is_equal_to("Lin".to_owned());
}

#[wasm_bindgen_test]
async fn text_field_with_a_literal_value_keeps_its_edit_when_its_label_changes() {
    let page = field(json!({"value": "fixed"})).await;
    type_in(&control(&page, "name"), "edited", false).await;

    page.send(
        json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": [
        {"id": "name", "component": "TextField", "label": "Full name", "value": "fixed"}]}}),
    )
    .await;

    let label = page.node("name").query_selector("label").unwrap().unwrap();
    assert_that!(label.text_content()).is_equal_to(Some("Full name".to_owned()));
    assert_that!(input(&page, "name").value()).is_equal_to("edited".to_owned());
}

#[wasm_bindgen_test]
async fn slider_with_an_unset_value_announces_no_value_text() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Slider", "label": "Volume", "max": 100,
                "value": {"@path": "/vol"}}]),
        json!({}),
    )
    .await;

    assert_that!(input(&page, "root").has_attribute("aria-valuetext")).is_false();
}
