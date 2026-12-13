//! Button on a live page: the action a click fires, local and gated functions, `openUrl`, the
//! button's name and its native activation.

use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, HtmlElement};
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::page::{Mounted, text};
use crate::support::controls::role;

/// A Button `go` labelled `Go` firing `action`, with `extra` props, on `data`.
async fn button(action: Value, extra: Value, data: Value) -> Mounted {
    let mut button = json!({"id": "go", "component": "Button", "child": "label",
        "action": action});
    if let (Some(button), Some(extra)) = (button.as_object_mut(), extra.as_object()) {
        button.extend(extra.clone());
    }
    Mounted::new(
        json!([{"id": "root", "component": "Column", "children": ["go"]},
               button, text("label", json!("Go"))]),
        data,
    )
    .await
}

/// Clicks node `id` as a user does, then lets the effects run.
async fn click(page: &Mounted, id: &str) {
    page.node(id).unchecked_into::<HtmlElement>().click();
    leptos::task::tick().await;
}

/// The messages sent under `key`, in order.
fn sent(page: &Mounted, key: &str) -> Vec<Value> {
    page.sent
        .borrow()
        .iter()
        .filter_map(|message| message.get(key).cloned())
        .collect()
}

fn open_url(url: &str) -> Value {
    json!({"functionCall": {"@call": "openUrl", "args": {"url": url}}})
}

#[wasm_bindgen_test]
async fn button_click_sends_the_event_with_its_resolved_context() {
    let action = json!({"event": {"name": "buy", "context": {"sku": {"@path": "/sku"}}}});
    let page = button(action, json!({}), json!({"sku": "sku-42"})).await;

    click(&page, "go").await;

    let actions = sent(&page, "action");
    assert_that!(actions).has_length(1);
    assert_that!(actions[0]["name"]).is_equal_to(json!("buy"));
    assert_that!(actions[0]["sourceComponentId"]).is_equal_to(json!("go"));
    assert_that!(actions[0]["context"]).is_equal_to(json!({"sku": "sku-42"}));
    assert_that!(page.errors.borrow().clone()).is_empty();
}

#[wasm_bindgen_test]
async fn button_click_open_url_hands_the_url_to_the_opener() {
    let page = button(open_url("https://example.com/a"), json!({}), json!({})).await;

    click(&page, "go").await;

    assert_that!(page.opened.urls()).is_equal_to(vec!["https://example.com/a".to_owned()]);
    assert_that!(page.errors.borrow().clone()).is_empty();
}

#[wasm_bindgen_test]
async fn button_click_open_url_refused_scheme_opens_nothing_and_reports() {
    let page = button(open_url("javascript:alert(1)"), json!({}), json!({})).await;

    click(&page, "go").await;

    assert_that!(page.opened.urls()).is_empty();
    let errors = sent(&page, "error");
    assert_that!(errors).has_length(1);
    // `openUrl` ran and refused the scheme: a local function that fails.
    assert_that!(errors[0]["code"]).is_equal_to(json!("EXECUTION_ERROR"));
}

#[wasm_bindgen_test]
async fn button_programmatic_invoke_of_a_gated_function_is_refused() {
    let page = button(open_url("https://example.com/a"), json!({}), json!({})).await;
    let [node] = page.host.nodes("s", "go")[..] else {
        panic!("one node stands for `go`");
    };

    page.host
        .invoke_with("s", node, "action", None, false)
        .unwrap();
    leptos::task::tick().await;

    assert_that!(page.opened.urls()).is_empty();
    let errors = sent(&page, "error");
    assert_that!(errors).has_length(1);
    assert_that!(errors[0]["code"]).is_equal_to(json!("EXPRESSION_ERROR"));
    assert_that!(errors[0]["message"].as_str().unwrap()).contains("openUrl");
}

#[wasm_bindgen_test]
async fn button_without_a_label_is_named_by_its_child() {
    let page = button(json!({"event": {"name": "go"}}), json!({}), json!({})).await;
    let element = page.node("go");

    let named_by = element.get_attribute("aria-labelledby").unwrap();
    let content: Element = leptos::prelude::document()
        .get_element_by_id(&named_by)
        .unwrap();

    assert_that!(content.text_content()).is_equal_to(Some("Go".to_owned()));
    assert_that!(element.contains(Some(&content))).is_true();
    assert_that!(element.get_attribute("aria-label")).is_none();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn button_explicit_label_wins_over_its_child() {
    let extra = json!({"accessibility": {"label": "Proceed"}});
    let page = button(json!({"event": {"name": "go"}}), extra, json!({})).await;
    let element = page.node("go");

    assert_that!(element.get_attribute("aria-label")).is_equal_to(Some("Proceed".to_owned()));
    assert_that!(element.get_attribute("aria-labelledby")).is_none();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn button_renders_a_native_button_of_type_button() {
    let page = button(json!({"event": {"name": "go"}}), json!({}), json!({})).await;
    let element = page.node("go");

    // A native button turns Enter and Space into a click; a synthetic key event cannot show it.
    assert_that!(element.local_name()).is_equal_to("button".to_owned());
    assert_that!(element.get_attribute("type")).is_equal_to(Some("button".to_owned()));
    assert_that!(role(&element)).is_equal_to(Some("button".to_owned()));
}

#[wasm_bindgen_test]
async fn button_variant_sets_its_token_and_defaults_to_default() {
    let borderless = button(
        json!({"event": {"name": "go"}}),
        json!({"variant": "borderless"}),
        json!({}),
    )
    .await;
    let primary = button(
        json!({"event": {"name": "go"}}),
        json!({"variant": "primary"}),
        json!({}),
    )
    .await;
    let plain = button(json!({"event": {"name": "go"}}), json!({}), json!({})).await;

    assert_that!(borderless.node("go").get_attribute("data-variant"))
        .is_equal_to(Some("borderless".to_owned()));
    assert_that!(primary.node("go").get_attribute("data-variant"))
        .is_equal_to(Some("primary".to_owned()));
    assert_that!(plain.node("go").get_attribute("data-variant"))
        .is_equal_to(Some("default".to_owned()));
}
