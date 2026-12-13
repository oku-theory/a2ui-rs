//! Icon on a live page: a table glyph or a checked `{svgPath}`, decorative unless labelled, and
//! anything else the hidden fallback.

use leptos::web_sys::Element;
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::page::Mounted;

/// A Column holding Icon `n` named `name`, with `extra` props.
async fn icon(name: Value, extra: Value) -> Mounted {
    let mut node = json!({"id": "n", "component": "Icon", "name": name});
    if let (Some(node), Some(extra)) = (node.as_object_mut(), extra.as_object()) {
        node.extend(extra.clone());
    }
    Mounted::new(
        json!([{"id": "root", "component": "Column", "children": ["n"]}, node]),
        json!({"p": "M1 1L2 2z"}),
    )
    .await
}

fn svg(page: &Mounted) -> Option<Element> {
    page.node("n").query_selector("svg").unwrap()
}

fn fallback(page: &Mounted) -> Option<Element> {
    page.node("n")
        .query_selector(".a2ui-fallback[data-state=\"unknown-icon\"]")
        .unwrap()
}

#[wasm_bindgen_test]
async fn icon_table_name_draws_its_glyph_hidden_from_assistive_technology() {
    let page = icon(json!("check"), json!({})).await;

    let svg = svg(&page).unwrap();
    assert_that!(svg.namespace_uri()).is_equal_to(Some("http://www.w3.org/2000/svg".to_owned()));
    assert_that!(svg.get_attribute("viewBox")).is_equal_to(Some("0 0 24 24".to_owned()));
    assert_that!(svg.get_attribute("aria-hidden")).is_equal_to(Some("true".to_owned()));
    assert_that!(svg.get_attribute("focusable")).is_equal_to(Some("false".to_owned()));
    assert_that!(svg.get_attribute("data-icon")).is_equal_to(Some("check".to_owned()));
    let path = svg.query_selector("path").unwrap().unwrap();
    assert_that!(path.get_attribute("d").unwrap()).starts_with("M");
    assert_that!(page.node("n").has_attribute("role")).is_false();
    assert_that!(fallback(&page)).is_none();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn icon_labelled_is_a_named_img() {
    let page = icon(
        json!("star"),
        json!({"accessibility": {"label": "Favourite"}}),
    )
    .await;

    assert_that!(page.node("n").get_attribute("role")).is_equal_to(Some("img".to_owned()));
    assert_that!(page.node("n").get_attribute("aria-label"))
        .is_equal_to(Some("Favourite".to_owned()));
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn icon_name_outside_the_catalog_is_refused_before_rendering() {
    for name in [
        json!("rocket"),
        json!("<svg onload=alert(1)>"),
        json!("Check"),
    ] {
        let page = icon(name.clone(), json!({})).await;

        assert_that!(page.has("[data-node=\"n\"]"))
            .named(&name.to_string())
            .is_false();
        assert_that!(page.has("[onload]")).is_false();
        assert_that!(page.errors.borrow().clone()).is_not_empty();
    }
}

#[wasm_bindgen_test]
async fn icon_bound_name_renders_the_hidden_fallback() {
    // The runtime leaves a bound `name` unresolved, as no glyph name: the fallback shows.
    let page = icon(json!({"@path": "/name"}), json!({})).await;

    assert_that!(svg(&page)).is_none();
    assert_that!(fallback(&page).unwrap().has_attribute("hidden")).is_true();
    assert_that!(page.node("n").get_attribute("data-state"))
        .is_equal_to(Some("resolved".to_owned()));
}

#[wasm_bindgen_test]
async fn icon_valid_svg_path_draws_the_agent_s_path_with_no_name() {
    let page = icon(json!({"svgPath": "M0 0L24 24z"}), json!({})).await;

    let svg = svg(&page).unwrap();
    assert_that!(svg.has_attribute("data-icon")).is_false();
    assert_that!(
        svg.query_selector("path")
            .unwrap()
            .unwrap()
            .get_attribute("d")
    )
    .is_equal_to(Some("M0 0L24 24z".to_owned()));
}

#[wasm_bindgen_test]
async fn icon_bound_svg_path_follows_the_model() {
    let page = icon(json!({"svgPath": {"@path": "/p"}}), json!({})).await;
    assert_that!(
        svg(&page)
            .unwrap()
            .query_selector("path")
            .unwrap()
            .unwrap()
            .get_attribute("d")
    )
    .is_equal_to(Some("M1 1L2 2z".to_owned()));

    page.send(
        json!({"version": "1.0", "updateDataModel": {"surfaceId": "s", "path": "/p",
        "value": "M0 0\"/><script>alert(1)</script>"}}),
    )
    .await;
    assert_that!(svg(&page)).is_none();
    assert_that!(fallback(&page)).is_some();
    assert_that!(page.has("script")).is_false();
}

#[wasm_bindgen_test]
async fn icon_malformed_svg_path_renders_the_hidden_fallback() {
    for path in ["M0 0\"/><script>alert(1)</script>", "M0 0 url(#x)", "L0 0"] {
        let page = icon(json!({"svgPath": path}), json!({})).await;

        assert_that!(svg(&page)).named(path).is_none();
        assert_that!(fallback(&page)).named(path).is_some();
        assert_that!(page.has("script")).is_false();
    }
}

#[wasm_bindgen_test]
async fn icon_takes_its_text_s_size_and_color() {
    a2ui_leptos::inject_structural_css(None).unwrap();
    let page = icon(json!("check"), json!({})).await;

    let svg = svg(&page).unwrap();
    assert_that!(crate::page::computed(&svg, "fill"))
        .is_equal_to(crate::page::computed(&page.node("n"), "color"));
    assert_that!(crate::page::computed(&svg, "width"))
        .is_equal_to(crate::page::computed(&page.node("n"), "font-size"));
}
