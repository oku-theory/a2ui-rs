//! CheckBox and ChoicePicker on a live page: two-way binding, literal and refused writes, the
//! radio and checkbox variants, the filter box, labels and inert markup.

use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, HtmlInputElement};
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::inputs::{model, type_in};
use crate::page::{Mounted, text};
use crate::support::controls::{checked, role};

/// A CheckBox bound by `value` beside a Text reading `/agreed`.
async fn check_box(value: Value) -> Mounted {
    Mounted::new(
        json!([
            {"id": "root", "component": "Column", "children": ["box", "echo"]},
            {"id": "box", "component": "CheckBox", "label": "Agree", "value": value},
            text("echo", json!({"@path": "/agreed"})),
        ]),
        json!({"agreed": false}),
    )
    .await
}

/// A ChoicePicker over options a, b and c, with `extra` props, beside a Text reading `/pick`.
async fn picker(extra: Value, pick: Value) -> Mounted {
    let mut picker = json!({"id": "pick", "component": "ChoicePicker", "label": "Letter",
        "options": [{"label": "Alpha", "value": "a"}, {"label": "Beta", "value": "b"},
                    {"label": "Gamma", "value": "c"}],
        "value": {"@path": "/pick"}});
    if let (Some(picker), Some(extra)) = (picker.as_object_mut(), extra.as_object()) {
        picker.extend(extra.clone());
    }
    Mounted::new(
        json!([
            {"id": "root", "component": "Column", "children": ["pick", "echo"]},
            picker,
            text("echo", json!({"@path": "/pick"})),
        ]),
        json!({"pick": pick}),
    )
    .await
}

/// The checkboxes and radios inside node `id`, in document order.
fn boxes(page: &Mounted, id: &str) -> Vec<HtmlInputElement> {
    let found = page
        .node(id)
        .query_selector_all("input[type=checkbox], input[type=radio]")
        .unwrap();
    (0..found.length())
        .filter_map(|index| found.item(index))
        .map(JsCast::unchecked_into)
        .collect()
}

/// Which of the inputs inside node `id` are checked.
fn states(page: &Mounted, id: &str) -> Vec<bool> {
    boxes(page, id)
        .iter()
        .map(HtmlInputElement::checked)
        .collect()
}

async fn click(input: &HtmlInputElement) {
    input.click();
    leptos::task::tick().await;
}

#[wasm_bindgen_test]
async fn check_box_click_writes_the_model_and_updates_dependents() {
    let page = check_box(json!({"@path": "/agreed"})).await;
    let control = &boxes(&page, "box")[0];
    assert_that!(control.checked()).is_false();

    click(control).await;

    assert_that!(model(&page, "agreed")).is_equal_to(json!(true));
    assert_that!(control.checked()).is_true();
    assert_that!(page.node("echo").text_content()).is_equal_to(Some("true".to_owned()));

    click(control).await;
    assert_that!(model(&page, "agreed")).is_equal_to(json!(false));
    assert_that!(*page.errors.borrow()).is_empty();
}

#[wasm_bindgen_test]
async fn check_box_follows_a_model_change() {
    let page = check_box(json!({"@path": "/agreed"})).await;

    page.send(json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/agreed", "value": true}}))
        .await;

    assert_that!(states(&page, "box")).is_equal_to(vec![true]);
}

#[wasm_bindgen_test]
async fn check_box_with_a_literal_value_toggles_locally_and_writes_nothing() {
    let page = check_box(json!(true)).await;
    let control = &boxes(&page, "box")[0];
    assert_that!(control.checked()).is_true();

    click(control).await;

    assert_that!(control.checked()).is_false();
    assert_that!(model(&page, "agreed")).is_equal_to(json!(false));
    assert_that!(*page.errors.borrow()).is_empty();
}

#[wasm_bindgen_test]
async fn check_box_write_the_runtime_refuses_is_reported_and_shows_the_model() {
    // `/agreed` is a boolean, so nothing can be written below it.
    let page = check_box(json!({"@path": "/agreed/now"})).await;
    let control = &boxes(&page, "box")[0];

    click(control).await;

    assert_that!(model(&page, "agreed")).is_equal_to(json!(false));
    assert_that!(control.checked()).is_false();
    let errors = page.errors.borrow();
    assert_that!(errors.len()).is_equal_to(1);
    assert_that!(errors[0]).contains("TraversePrimitive");
}

#[wasm_bindgen_test]
async fn check_box_is_named_by_its_label_and_keeps_markup_inert() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "CheckBox", "label": "<b>Agree</b>",
                "value": {"@path": "/a"}}]),
        json!({"a": true}),
    )
    .await;
    let control = &boxes(&page, "root")[0];
    let label = page.node("root").query_selector("label").unwrap().unwrap();

    assert_that!(label.get_attribute("for")).is_equal_to(Some(control.id()));
    assert_that!(label.text_content()).is_equal_to(Some("<b>Agree</b>".to_owned()));
    assert_that!(page.has("b")).is_false();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn choice_picker_mutually_exclusive_is_a_radiogroup_named_by_its_legend() {
    let page = picker(json!({}), json!(["b"])).await;
    let group = page.node("pick");
    let inputs = boxes(&page, "pick");

    assert_that!(group.local_name()).is_equal_to("fieldset".to_owned());
    assert_that!(group.get_attribute("role")).is_equal_to(Some("radiogroup".to_owned()));
    let legend = group.query_selector("legend").unwrap().unwrap();
    assert_that!(legend.text_content()).is_equal_to(Some("Letter".to_owned()));
    assert_that!(
        inputs
            .iter()
            .map(HtmlInputElement::type_)
            .collect::<Vec<_>>()
    )
    .is_equal_to(vec!["radio".to_owned(); 3]);
    let name = inputs[0].name();
    assert_that!(name.is_empty()).is_false();
    assert_that!(inputs.iter().all(|input| input.name() == name)).is_true();
    assert_that!(states(&page, "pick")).is_equal_to(vec![false, true, false]);
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn choice_picker_radio_click_writes_the_one_chosen_value() {
    let page = picker(json!({}), json!(["b"])).await;

    click(&boxes(&page, "pick")[2]).await;

    assert_that!(model(&page, "pick")).is_equal_to(json!(["c"]));
    assert_that!(states(&page, "pick")).is_equal_to(vec![false, false, true]);
    assert_that!(*page.errors.borrow()).is_empty();
}

#[wasm_bindgen_test]
async fn choice_picker_multiple_selection_writes_the_checked_values_in_option_order() {
    let page = picker(json!({"variant": "multipleSelection"}), json!(["c"])).await;
    let inputs = boxes(&page, "pick");
    assert_that!(page.node("pick").get_attribute("role")).is_none();
    assert_that!(
        inputs
            .iter()
            .map(HtmlInputElement::type_)
            .collect::<Vec<_>>()
    )
    .is_equal_to(vec!["checkbox".to_owned(); 3]);

    click(&inputs[0]).await;
    assert_that!(model(&page, "pick")).is_equal_to(json!(["a", "c"]));

    click(&inputs[2]).await;
    assert_that!(model(&page, "pick")).is_equal_to(json!(["a"]));
    assert_that!(states(&page, "pick")).is_equal_to(vec![true, false, false]);
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn choice_picker_multiple_selection_keeps_the_model_values_no_option_has() {
    let page = picker(json!({"variant": "multipleSelection"}), json!(["z", "b"])).await;
    assert_that!(states(&page, "pick")).is_equal_to(vec![false, true, false]);

    click(&boxes(&page, "pick")[0]).await;

    assert_that!(model(&page, "pick")).is_equal_to(json!(["a", "b", "z"]));
}

#[wasm_bindgen_test]
async fn choice_picker_exclusive_shows_only_the_model_s_first_value() {
    let page = picker(json!({}), json!(["a", "c"])).await;

    assert_that!(states(&page, "pick")).is_equal_to(vec![true, false, false]);

    click(&boxes(&page, "pick")[1]).await;
    assert_that!(model(&page, "pick")).is_equal_to(json!(["b"]));
}

#[wasm_bindgen_test]
async fn choice_picker_follows_a_model_change() {
    let page = picker(json!({"variant": "multipleSelection"}), json!([])).await;

    page.send(json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/pick", "value": ["a", "c"]}}))
        .await;

    assert_that!(states(&page, "pick")).is_equal_to(vec![true, false, true]);
}

#[wasm_bindgen_test]
async fn choice_picker_with_a_literal_value_selects_locally_and_writes_nothing() {
    let page = picker(json!({"value": ["a"]}), json!(["b"])).await;
    assert_that!(states(&page, "pick")).is_equal_to(vec![true, false, false]);

    click(&boxes(&page, "pick")[1]).await;

    assert_that!(states(&page, "pick")).is_equal_to(vec![false, true, false]);
    assert_that!(model(&page, "pick")).is_equal_to(json!(["b"]));
    assert_that!(*page.errors.borrow()).is_empty();
}

#[wasm_bindgen_test]
async fn choice_picker_write_the_runtime_refuses_is_reported_and_shows_the_model() {
    // `/pick` is a string, so nothing can be written below it.
    let page = picker(
        json!({"variant": "multipleSelection", "value": {"@path": "/pick/set"}}),
        json!("b"),
    )
    .await;

    click(&boxes(&page, "pick")[0]).await;

    assert_that!(model(&page, "pick")).is_equal_to(json!("b"));
    assert_that!(states(&page, "pick")).is_equal_to(vec![false, false, false]);
    let errors = page.errors.borrow();
    assert_that!(errors.len()).is_equal_to(1);
    assert_that!(errors[0]).contains("TraversePrimitive");
}

#[wasm_bindgen_test]
async fn choice_picker_filter_hides_the_options_whose_label_lacks_its_text() {
    let page = picker(json!({"filterable": true}), json!(["a"])).await;
    let search: HtmlInputElement = page
        .node("pick")
        .query_selector("input[type=search]")
        .unwrap()
        .unwrap_or_else(|| panic!("no search box"))
        .unchecked_into();
    assert_that!(search.get_attribute("aria-label")).is_equal_to(Some("Letter".to_owned()));
    let hidden = |page: &Mounted| -> Vec<bool> {
        let options = page.node("pick").query_selector_all("label").unwrap();
        (0..options.length())
            .filter_map(|index| options.item(index))
            .map(|option| option.unchecked_into::<Element>().has_attribute("hidden"))
            .collect()
    };
    assert_that!(hidden(&page)).is_equal_to(vec![false, false, false]);

    type_in(&search.clone().unchecked_into(), "PH", false).await;
    assert_that!(hidden(&page)).is_equal_to(vec![false, true, true]);

    type_in(&search.unchecked_into(), "", false).await;
    assert_that!(hidden(&page)).is_equal_to(vec![false, false, false]);
    assert_that!(model(&page, "pick")).is_equal_to(json!(["a"]));
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn choice_picker_unfiltered_has_no_search_box_and_chips_mark_the_group() {
    let plain = picker(json!({}), json!([])).await;
    assert_that!(plain.has("input[type=search]")).is_false();
    assert_that!(plain.has(".a2ui-choice-chips")).is_false();

    let chips = picker(json!({"displayStyle": "chips"}), json!([])).await;
    assert_that!(chips.has(".a2ui-choice-chips")).is_true();
}

#[wasm_bindgen_test]
async fn choice_picker_keeps_option_markup_inert() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "ChoicePicker", "label": "<i>L</i>",
                "options": [{"label": "<b>x</b>", "value": "<img src=y>"}],
                "value": {"@path": "/p"}}]),
        json!({"p": ["<img src=y>"]}),
    )
    .await;

    assert_that!(page.has("b, i, img")).is_false();
    assert_that!(states(&page, "root")).is_equal_to(vec![true]);
    assert_that!(page.node("root").text_content()).is_equal_to(Some("<i>L</i><b>x</b>".to_owned()));
}

#[wasm_bindgen_test]
async fn choice_picker_of_one_option_answers_as_its_group_in_the_harness() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "ChoicePicker", "label": "Letter",
                "options": [{"label": "Alpha", "value": "a"}], "value": ["a"]}]),
        json!({}),
    )
    .await;
    let node = page.node("root");

    assert_that!(role(&node)).is_equal_to(Some("radiogroup".to_owned()));
    assert_that!(checked(&node)).is_none();
}
