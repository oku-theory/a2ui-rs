//! The structure components on a live page: their DOM, their closed tokens, the safety of their
//! text sinks, their accessibility mapping and the structural CSS that lays them out.

use a2ui_leptos::{STRUCTURAL_CSS, inject_structural_css};
use leptos::prelude::document;
use leptos::wasm_bindgen::JsValue;
use serde_json::json;
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::page::{Mounted, computed, text};

#[wasm_bindgen_test]
async fn text_renders_one_paragraph_each_with_the_inline_subset() {
    let page = Mounted::new(
        json!([text("root", json!("**a** *b* `c`\n\nsecond"))]),
        json!({}),
    )
    .await;

    let root = page.node("root");
    assert_that!(root.tag_name()).is_equal_to("DIV".to_owned());
    assert_that!(root.class_name()).is_equal_to("a2ui-text".to_owned());
    assert_that!(root.get_attribute("data-variant")).is_equal_to(Some("body".to_owned()));
    assert_that!(root.query_selector_all("p").unwrap().length()).is_equal_to(2);
    for (selector, content) in [("p strong", "a"), ("p em", "b"), ("p code", "c")] {
        let found = root.query_selector(selector).unwrap().unwrap();
        assert_that!(found.text_content()).is_equal_to(Some(content.to_owned()));
    }
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn text_variant_in_the_catalog_enum_is_its_data_variant() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Text", "text": "t", "variant": "caption"}]),
        json!({}),
    )
    .await;

    let root = page.node("root");
    assert_that!(root.get_attribute("data-variant")).is_equal_to(Some("caption".to_owned()));
}

/// A hostile token is refused before any renderer runs: the renderer's own closed set
/// (`components::token`, tested natively) is the second line, this the first.
#[wasm_bindgen_test]
async fn hostile_tokens_are_refused_and_reach_no_attribute() {
    let hostile = "x\" onclick=\"window.a2uiPwned = 3";
    let page = Mounted::new(
        json!([
            {"id": "root", "component": "Row", "children": ["t"], "justify": hostile},
            {"id": "t", "component": "Text", "text": "t", "variant": hostile},
        ]),
        json!({}),
    )
    .await;

    assert_that!(page.has("[onclick]")).is_false();
    assert_that!(page.has("[data-node]")).is_false();
    assert_that!(page.errors.borrow().join("\n")).contains("SchemaViolation { at: \"/justify\"");
}

#[wasm_bindgen_test]
async fn text_markup_is_text_and_runs_nothing() {
    let hostile =
        "<script>window.a2uiPwned = 1</script><img src=x onerror=\"window.a2uiPwned = 2\">";
    let page = Mounted::new(json!([text("root", json!(hostile))]), json!({})).await;

    assert_that!(page.has("script")).is_false();
    assert_that!(page.has("img")).is_false();
    assert_that!(page.node("root").text_content()).is_equal_to(Some(hostile.to_owned()));
    let flag = js_sys::Reflect::get(
        &leptos::web_sys::window().unwrap(),
        &JsValue::from_str("a2uiPwned"),
    );
    assert_that!(flag.unwrap().is_undefined()).is_true();
}

#[wasm_bindgen_test]
async fn row_and_column_set_their_tokens_and_the_css_lays_them_out() {
    inject_structural_css(None).unwrap();
    let page = Mounted::new(
        json!([
            {"id": "root", "component": "Column", "children": ["row"], "align": "center"},
            {"id": "row", "component": "Row", "children": ["a", "b"],
             "justify": "spaceBetween", "align": "end"},
            text("a", json!("A")),
            text("b", json!("B")),
        ]),
        json!({}),
    )
    .await;

    let (column, row) = (page.node("root"), page.node("row"));
    assert_that!(column.class_name()).is_equal_to("a2ui-column".to_owned());
    assert_that!(column.get_attribute("data-justify")).is_equal_to(Some("start".to_owned()));
    assert_that!(computed(&column, "flex-direction")).is_equal_to("column".to_owned());
    assert_that!(computed(&column, "align-items")).is_equal_to("center".to_owned());
    assert_that!(row.class_name()).is_equal_to("a2ui-row".to_owned());
    assert_that!(computed(&row, "flex-direction")).is_equal_to("row".to_owned());
    assert_that!(computed(&row, "justify-content")).is_equal_to("space-between".to_owned());
    assert_that!(computed(&row, "align-items")).is_equal_to("end".to_owned());
    assert_that!(row.has_attribute("role")).is_false();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn card_is_a_section_around_its_child() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Card", "child": "t"}, text("t", json!("T"))]),
        json!({}),
    )
    .await;

    let card = page.node("root");
    assert_that!(card.tag_name()).is_equal_to("SECTION".to_owned());
    assert_that!(card.class_name()).is_equal_to("a2ui-card".to_owned());
    assert_that!(card.query_selector("[data-node=\"t\"]").unwrap().is_some()).is_true();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn divider_axis_sets_its_orientation_and_a_vertical_one_has_no_width() {
    inject_structural_css(None).unwrap();
    let page = Mounted::new(
        json!([
            {"id": "root", "component": "Row", "children": ["v", "h"]},
            {"id": "v", "component": "Divider", "axis": "vertical"},
            {"id": "h", "component": "Divider"},
        ]),
        json!({}),
    )
    .await;

    let (vertical, horizontal) = (page.node("v"), page.node("h"));
    assert_that!(vertical.tag_name()).is_equal_to("HR".to_owned());
    assert_that!(vertical.get_attribute("data-axis")).is_equal_to(Some("vertical".to_owned()));
    assert_that!(vertical.get_attribute("aria-orientation"))
        .is_equal_to(Some("vertical".to_owned()));
    assert_that!(computed(&vertical, "width")).is_equal_to("0px".to_owned());
    assert_that!(horizontal.get_attribute("aria-orientation"))
        .is_equal_to(Some("horizontal".to_owned()));
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn accessibility_label_and_description_reach_the_element() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Text", "text": "T",
                "accessibility": {"label": "L", "description": "D"}}]),
        json!({}),
    )
    .await;

    let root = page.node("root");
    assert_that!(root.get_attribute("aria-label")).is_equal_to(Some("L".to_owned()));
    assert_that!(root.get_attribute("role")).is_equal_to(Some("group".to_owned()));
    let id = root.get_attribute("aria-describedby").unwrap();
    let description = document().get_element_by_id(&id).unwrap();
    assert_that!(description.class_name()).is_equal_to("a2ui-visually-hidden".to_owned());
    assert_that!(description.text_content()).is_equal_to(Some("D".to_owned()));
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn live_region_is_announced_before_its_text_changes() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Text", "text": {"@path": "/t"},
                "accessibility": {"live": "assertive"}}]),
        json!({"t": "before"}),
    )
    .await;
    let root = page.node("root");
    assert_that!(root.get_attribute("aria-live")).is_equal_to(Some("assertive".to_owned()));

    page.send(json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/t", "value": "after"}}))
        .await;

    assert_that!(page.node("root").is_same_node(Some(&root))).is_true();
    assert_that!(root.get_attribute("aria-live")).is_equal_to(Some("assertive".to_owned()));
    assert_that!(root.text_content()).is_equal_to(Some("after".to_owned()));
}

#[wasm_bindgen_test]
async fn live_region_keeps_its_paragraphs_when_only_its_label_changes() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Text", "text": "same",
                "accessibility": {"live": "polite"}}]),
        json!({}),
    )
    .await;
    let paragraph = page.node("root").first_element_child().unwrap();

    page.send(
        json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": [
        {"id": "root", "component": "Text", "text": "same",
         "accessibility": {"live": "polite", "label": "L"}}]}}),
    )
    .await;

    let root = page.node("root");
    assert_that!(root.get_attribute("aria-label")).is_equal_to(Some("L".to_owned()));
    assert_that!(
        root.first_element_child()
            .unwrap()
            .is_same_node(Some(&paragraph))
    )
    .is_true();
}

#[wasm_bindgen_test]
async fn hidden_node_is_inert_and_out_of_the_accessibility_tree() {
    let page = Mounted::new(
        json!([
            {"id": "root", "component": "Card", "child": "t",
             "accessibility": {"hidden": true, "description": "D"}},
            text("t", json!("T")),
        ]),
        json!({}),
    )
    .await;

    let card = page.node("root");
    assert_that!(card.has_attribute("hidden")).is_true();
    assert_that!(card.get_attribute("aria-hidden")).is_equal_to(Some("true".to_owned()));
    assert_that!(card.has_attribute("inert")).is_true();
    assert_that!(card.has_attribute("aria-describedby")).is_false();
    assert_that!(page.has(".a2ui-visually-hidden")).is_false();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn weight_grows_the_node_and_an_invalid_one_sets_nothing() {
    let page = Mounted::new(
        json!([
            {"id": "root", "component": "Row", "children": ["a", "b"]},
            {"id": "a", "component": "Text", "text": "A", "weight": 2},
            {"id": "b", "component": "Text", "text": "B", "weight": -1},
        ]),
        json!({}),
    )
    .await;

    assert_that!(page.node("a").get_attribute("style"))
        .is_equal_to(Some("flex-grow: 2;".to_owned()));
    assert_that!(computed(&page.node("a"), "flex-grow")).is_equal_to("2".to_owned());
    assert_that!(page.node("b").get_attribute("style").unwrap_or_default()).is_empty();
}

#[wasm_bindgen_test]
fn structural_css_keeps_focus_forced_colors_and_reduced_motion() {
    for rule in [
        ".a2ui-surface :focus-visible",
        "@media (forced-colors: active)",
        "@media (prefers-reduced-motion: reduce)",
        ".a2ui-visually-hidden",
    ] {
        assert_that!(STRUCTURAL_CSS).contains(rule);
    }
}
