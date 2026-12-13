//! Checks on a live page: an error marks the control invalid and blocks a Button without
//! disabling it, a warning or an info does neither, and every message sits in a polite live
//! region that exists before its text and that the control names.

use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, HtmlElement};
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::page::{Mounted, text};

/// A check whose condition is the model's `/check`.
fn check() -> Value {
    json!([{"condition": {"@path": "/check"}, "message": "Fix this"}])
}

/// A failed check of `severity` carrying `code`, as the model's `/check` holds it.
fn failed(severity: &str) -> Value {
    json!({"valid": false, "code": "CODE", "severity": severity})
}

/// A Column holding node `n` of component `kind` with `props` and the check, on `data`.
async fn one(kind: &str, props: Value, data: Value) -> Mounted {
    let mut node = json!({"id": "n", "component": kind, "checks": check()});
    if let (Some(node), Some(props)) = (node.as_object_mut(), props.as_object()) {
        node.extend(props.clone());
    }
    let mut components = vec![
        json!({"id": "root", "component": "Column", "children": ["n"]}),
        node,
    ];
    if kind == "Button" {
        components.push(text("label", json!("Go")));
    }
    Mounted::new(Value::Array(components), data).await
}

/// A TextField `n` bound to `/v` with the check, on `/check` holding `check`.
async fn field(check: Value) -> Mounted {
    one(
        "TextField",
        json!({"label": "Name", "value": {"@path": "/v"}}),
        json!({"v": "", "check": check}),
    )
    .await
}

/// A Button `n` labelled `Go` firing the event `go`, with the check, on `/check` holding `check`.
async fn button(check: Value) -> Mounted {
    one(
        "Button",
        json!({"child": "label", "action": {"event": {"name": "go"}}}),
        json!({"check": check}),
    )
    .await
}

/// Sets the model's `/check` to `check`.
async fn set_check(page: &Mounted, check: Value) {
    page.send(
        json!({"version": "1.0", "updateDataModel": {"surfaceId": "s", "path": "/check",
        "value": check}}),
    )
    .await;
}

/// The control of node `n`: its `input`, or the node's element itself.
fn control(page: &Mounted) -> Element {
    let node = page.node("n");
    node.query_selector("input").unwrap().unwrap_or(node)
}

/// The check messages region of node `n`.
fn region(page: &Mounted) -> Element {
    page.parent
        .query_selector(".a2ui-checks")
        .unwrap()
        .unwrap_or_else(|| panic!("no checks region in {}", page.parent.outer_html()))
}

/// The ids `element`'s `aria-describedby` lists.
fn described_by(element: &Element) -> Vec<String> {
    element
        .get_attribute("aria-describedby")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// The event names sent so far.
fn events(page: &Mounted) -> Vec<Value> {
    page.sent
        .borrow()
        .iter()
        .filter_map(|message| message.pointer("/action/name").cloned())
        .collect()
}

async fn click(page: &Mounted) {
    page.node("n").unchecked_into::<HtmlElement>().click();
    leptos::task::tick().await;
}

#[wasm_bindgen_test]
async fn checks_error_marks_the_field_invalid_and_names_its_message() {
    let page = field(json!(false)).await;

    let input = control(&page);
    let region = region(&page);
    assert_that!(input.get_attribute("aria-invalid")).is_equal_to(Some("true".to_owned()));
    assert_that!(input.get_attribute("aria-errormessage")).is_equal_to(Some(region.id()));
    assert_that!(described_by(&input)).contains(region.id());
    assert_that!(region.get_attribute("aria-live")).is_equal_to(Some("polite".to_owned()));
    assert_that!(region.text_content()).is_equal_to(Some("Fix this".to_owned()));
    let message = region.query_selector(".a2ui-check").unwrap().unwrap();
    assert_that!(message.get_attribute("data-severity")).is_equal_to(Some("error".to_owned()));
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn checks_warning_and_info_keep_the_field_valid_and_show_their_message() {
    for severity in ["warning", "info"] {
        let page = field(failed(severity)).await;

        let input = control(&page);
        let region = region(&page);
        assert_that!(input.get_attribute("aria-invalid"))
            .named(severity)
            .is_none();
        assert_that!(input.get_attribute("aria-errormessage"))
            .named(severity)
            .is_none();
        assert_that!(described_by(&input))
            .named(severity)
            .contains(region.id());
        let message = region.query_selector(".a2ui-check").unwrap().unwrap();
        assert_that!(message.get_attribute("data-severity"))
            .named(severity)
            .is_equal_to(Some(severity.to_owned()));
        assert_that!(message.get_attribute("data-code"))
            .named(severity)
            .is_equal_to(Some("CODE".to_owned()));
        assert_that!(message.text_content())
            .named(severity)
            .is_equal_to(Some("Fix this".to_owned()));
    }
}

#[wasm_bindgen_test]
async fn checks_live_region_exists_before_its_text_and_outlives_it() {
    let page = field(json!(true)).await;
    let before = region(&page);
    let input = control(&page);
    assert_that!(before.text_content()).is_equal_to(Some(String::new()));
    assert_that!(input.get_attribute("aria-invalid")).is_none();
    assert_that!(described_by(&input)).does_not_contain(before.id());

    set_check(&page, json!(false)).await;

    let during = region(&page);
    assert_that!(during.is_same_node(Some(&before))).is_true();
    assert_that!(during.text_content()).is_equal_to(Some("Fix this".to_owned()));
    assert_that!(input.get_attribute("aria-invalid")).is_equal_to(Some("true".to_owned()));

    set_check(&page, json!(true)).await;

    let after = region(&page);
    assert_that!(after.is_same_node(Some(&before))).is_true();
    assert_that!(after.text_content()).is_equal_to(Some(String::new()));
    assert_that!(input.get_attribute("aria-invalid")).is_none();
    assert_that!(input.get_attribute("aria-errormessage")).is_none();
}

#[wasm_bindgen_test]
async fn checks_empty_region_takes_no_room_and_a_message_does() {
    a2ui_leptos::inject_structural_css(None).unwrap();
    let page = field(json!(true)).await;
    assert_that!(crate::page::computed(&region(&page), "position"))
        .is_equal_to("absolute".to_owned());

    set_check(&page, json!(false)).await;

    assert_that!(crate::page::computed(&region(&page), "position"))
        .is_equal_to("static".to_owned());
}

#[wasm_bindgen_test]
async fn checks_error_blocks_the_button_without_disabling_it() {
    let page = button(json!(false)).await;

    let element = page.node("n");
    assert_that!(element.get_attribute("aria-disabled")).is_equal_to(Some("true".to_owned()));
    assert_that!(element.get_attribute("aria-invalid")).is_equal_to(Some("true".to_owned()));
    assert_that!(element.has_attribute("disabled")).is_false();
    assert_that!(described_by(&element)).contains(region(&page).id());
    click(&page).await;
    assert_that!(events(&page)).is_empty();
    page.assert_accessible();

    set_check(&page, json!(true)).await;

    assert_that!(element.get_attribute("aria-disabled")).is_none();
    assert_that!(element.get_attribute("aria-invalid")).is_none();
    click(&page).await;
    assert_that!(events(&page)).is_equal_to(vec![json!("go")]);
}

#[wasm_bindgen_test]
async fn checks_warning_and_info_leave_the_button_enabled() {
    for severity in ["warning", "info"] {
        let page = button(failed(severity)).await;

        let element = page.node("n");
        assert_that!(element.get_attribute("aria-disabled"))
            .named(severity)
            .is_none();
        click(&page).await;
        assert_that!(events(&page))
            .named(severity)
            .is_equal_to(vec![json!("go")]);
    }
}

#[wasm_bindgen_test]
async fn checks_error_marks_every_input_control_invalid() {
    let cases = [
        (
            "TextField",
            json!({"label": "L", "value": {"@path": "/v"}, "variant": "longText"}),
            "textarea",
        ),
        (
            "Slider",
            json!({"label": "L", "value": {"@path": "/v"}, "max": 10}),
            "input",
        ),
        (
            "DateTimeInput",
            json!({"value": {"@path": "/v"}, "enableDate": true}),
            "input",
        ),
        (
            "CheckBox",
            json!({"label": "L", "value": {"@path": "/v"}}),
            "input",
        ),
        (
            "ChoicePicker",
            json!({"label": "L", "value": {"@path": "/v"},
                   "options": [{"label": "A", "value": "a"}]}),
            "fieldset",
        ),
    ];
    for (kind, props, selector) in cases {
        let page = one(kind, props, json!({"v": null, "check": false})).await;

        let node = page.node("n");
        let invalid = if node.matches(selector).unwrap() {
            node
        } else {
            node.query_selector(selector).unwrap().unwrap()
        };
        let region = region(&page);
        assert_that!(invalid.get_attribute("aria-invalid"))
            .named(kind)
            .is_equal_to(Some("true".to_owned()));
        assert_that!(invalid.get_attribute("aria-errormessage"))
            .named(kind)
            .is_equal_to(Some(region.id()));
        assert_that!(described_by(&invalid))
            .named(kind)
            .contains(region.id());
        page.assert_accessible();
    }
}

#[wasm_bindgen_test]
async fn checks_description_and_messages_are_both_named() {
    let page = one(
        "TextField",
        json!({"label": "Name", "value": {"@path": "/v"},
               "accessibility": {"description": "Your name"}}),
        json!({"v": "", "check": false}),
    )
    .await;

    let ids = described_by(&control(&page));
    assert_that!(ids).has_length(2);
    assert_that!(ids).contains(region(&page).id());
}

#[wasm_bindgen_test]
async fn checks_conformance_reader_keeps_a_child_s_checks_off_its_container() {
    let page = field(json!(false)).await;

    let container = page.node("root");
    let field = crate::support::executor::checks(&page.node("n"));
    let column = crate::support::executor::checks(&container);
    assert_that!(field.get("isValid")).is_equal_to(Some(&json!(false)));
    assert_that!(column.get("isValid")).is_equal_to(Some(&json!(true)));
    assert_that!(column.get("validationErrors")).is_equal_to(Some(&json!([])));
}

#[wasm_bindgen_test]
async fn checks_hidden_node_shows_and_names_no_message() {
    let page = one(
        "TextField",
        json!({"label": "Name", "value": {"@path": "/v"},
               "accessibility": {"hidden": true}}),
        json!({"v": "", "check": false}),
    )
    .await;

    let input = control(&page);
    assert_that!(page.has(".a2ui-checks")).is_false();
    assert_that!(input.get_attribute("aria-errormessage")).is_none();
    assert_that!(input.get_attribute("aria-describedby")).is_none();
}

#[wasm_bindgen_test]
async fn checks_node_without_checks_has_no_region() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "Column", "children": ["n"]},
               {"id": "n", "component": "TextField", "label": "Name",
                "value": {"@path": "/v"}}]),
        json!({"v": ""}),
    )
    .await;

    assert_that!(page.has(".a2ui-checks")).is_false();
    assert_that!(control(&page).get_attribute("aria-invalid")).is_none();
}
