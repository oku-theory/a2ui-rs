//! Browser checks, run by `just browser-test` in headless Chrome.
#![cfg(target_arch = "wasm32")]
#![expect(
    clippy::unwrap_used,
    reason = "a test file: clippy's test allowance misses #[wasm_bindgen_test] cases"
)]

#[path = "browser/button.rs"]
mod button;
#[path = "browser/checks.rs"]
mod checks;
#[path = "browser/choice.rs"]
mod choice;
#[path = "browser/components.rs"]
mod components;
#[path = "browser/date_time.rs"]
mod date_time;
#[path = "browser/icon.rs"]
mod icon;
#[path = "browser/inputs.rs"]
mod inputs;
#[path = "browser/list.rs"]
mod list;
#[path = "browser/media.rs"]
mod media;
#[path = "browser/modal.rs"]
mod modal;
#[path = "browser/page.rs"]
mod page;
mod support;
#[path = "browser/surface.rs"]
mod surface;
#[path = "browser/tabs.rs"]
mod tabs;

use a2ui_leptos::{Host, RendererRegistry};
use a2ui_runtime::{AgentMessage, MessageLimits};
use leptos::mount::mount_to;
use leptos::prelude::{ClassAttribute, ElementChild, IntoAny, IntoView, document};
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::HtmlElement;
use speculoos::prelude::*;
use support::a11y::{AxeRule, DomSnapshot, a11y_check};
use support::dom_snapshot::snapshot;
use support::executor::{run_accessibility, run_adapter, run_golden, yield_to_browser};
use support::golden::goldens;
use support::runner::{RUN, accessibility_cases, adapter_cases, read_accessibility, read_adapter};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test]
fn mount_to_empty_div_renders_child() {
    let host = document()
        .create_element("div")
        .unwrap()
        .unchecked_into::<HtmlElement>();
    document().body().unwrap().append_child(&host).unwrap();
    let handle = mount_to(host.clone(), || {
        leptos::html::p().child("mounted").into_view()
    });
    assert_that!(host.child_element_count()).is_equal_to(1);
    assert_that!(host.text_content()).is_equal_to(Some("mounted".to_owned()));
    drop(handle);
}

/// `tree` built as detached DOM: each element's text first, then its children.
fn built(tree: &DomSnapshot) -> leptos::web_sys::Element {
    let element = document().create_element(&tree.tag).unwrap();
    for (name, value) in &tree.attributes {
        element.set_attribute(name, value).unwrap();
    }
    if !tree.text.is_empty() {
        element.append_with_str_1(&tree.text).unwrap();
    }
    for child in &tree.children {
        element.append_child(&built(child)).unwrap();
    }
    element
}

#[wasm_bindgen_test]
fn snapshot_reads_tags_attributes_own_text_and_children() {
    let button = document().create_element("BUTTON").unwrap();
    button.set_attribute("aria-label", "Mute").unwrap();
    button.set_attribute("disabled", "").unwrap();
    let span = document().create_element("span").unwrap();
    span.set_attribute("id", "s").unwrap();
    span.append_with_str_1("te").unwrap();
    button.append_with_str_1("Mu").unwrap();
    button.append_child(&span).unwrap();
    button.append_with_str_1("!").unwrap();
    button
        .append_child(&document().create_comment("not text"))
        .unwrap();

    let tree = snapshot(&button);

    let expected = DomSnapshot::new("button")
        .attr("aria-label", "Mute")
        .attr("disabled", "")
        .text("Mu!")
        .child(DomSnapshot::new("span").attr("id", "s").text("te"));
    assert_that!(tree).is_equal_to(expected);
}

#[wasm_bindgen_test]
fn a11y_check_on_the_real_dom_finds_each_rule_and_passes_a_good_page() {
    let rules = [
        AxeRule::ButtonName,
        AxeRule::AriaValidAttrValue,
        AxeRule::AriaAllowedAttr,
        AxeRule::AriaHiddenFocus,
    ];
    let el = DomSnapshot::new;
    let bad = el("div")
        .child(el("button"))
        .child(el("span").attr("aria-live", "loud").text("x"))
        .child(el("div").attr("aria-checked", "true").text("x"))
        .child(
            el("div")
                .attr("aria-hidden", "true")
                .child(el("a").attr("href", "#").text("x")),
        );
    let good = el("div")
        .child(el("button").attr("aria-labelledby", "l"))
        .child(el("span").attr("id", "l").text("Send"))
        .child(el("span").attr("aria-live", "polite").text("x"))
        .child(
            el("div")
                .attr("role", "checkbox")
                .attr("aria-checked", "true")
                .attr("tabindex", "0")
                .text("x"),
        )
        .child(
            el("div")
                .attr("aria-hidden", "true")
                .attr("inert", "")
                .child(el("a").attr("href", "#").text("x")),
        );

    let found: Vec<AxeRule> = a11y_check(&snapshot(&built(&bad)), &rules)
        .iter()
        .map(|violation| violation.rule)
        .collect();

    assert_that!(found).is_equal_to(rules.to_vec());
    assert_that!(a11y_check(&snapshot(&built(&good)), &rules)).is_empty();
}

#[wasm_bindgen_test]
async fn a11y_check_passes_on_a_mounted_surface() {
    let registry = RendererRegistry::new()
        .with("Column", |ctx| {
            Ok(leptos::html::div()
                .class("a2ui-column")
                .child(ctx.children("children"))
                .into_any())
        })
        .with("Divider", |_| {
            Ok(leptos::html::button().child("Go").into_any())
        })
        .with("Text", |ctx| {
            Err(a2ui_leptos::Error::render(ctx.node(), "no"))
        });
    let host = Host::builder(a2ui_catalog_basic::fresh_catalog().unwrap())
        .registry(registry)
        .on_outbound(|_| {})
        .build()
        .unwrap();
    let parent = document()
        .create_element("div")
        .unwrap()
        .unchecked_into::<HtmlElement>();
    document().body().unwrap().append_child(&parent).unwrap();
    let _handle = host.mount_surface("s", &parent).unwrap();
    let create = serde_json::json!({"version": "1.0", "createSurface": {
        "surfaceId": "s", "catalogId": a2ui_catalog_basic::CATALOG_ID, "components": [
            {"id": "root", "component": "Column", "children": ["d", "t"]},
            {"id": "d", "component": "Divider"},
            {"id": "t", "component": "Text", "text": "T"}]}});
    host.handle(AgentMessage::from_json(&create, &MessageLimits::default()).unwrap())
        .unwrap();
    leptos::task::tick().await;

    let rules = [
        AxeRule::ButtonName,
        AxeRule::AriaValidAttrValue,
        AxeRule::AriaAllowedAttr,
        AxeRule::AriaHiddenFocus,
    ];
    let tree = snapshot(&parent);
    assert_that!(tree.children.len()).is_equal_to(1);
    assert_that!(a11y_check(&tree, &rules)).is_empty();
}

#[wasm_bindgen_test]
async fn adapter_suite_run_cases_pass() {
    let mut ran = Vec::new();
    let mut failures = Vec::new();
    for case in adapter_cases().unwrap() {
        if !RUN.contains(&case.name.as_str()) {
            continue;
        }
        yield_to_browser().await.unwrap();
        let read = read_adapter(&case).unwrap();
        if let Err(failure) = run_adapter(&read, &case.at()).await {
            failures.push(failure);
        }
        ran.push(case.name);
    }

    assert_that!(failures.join("\n\n")).is_empty();
    assert_that!(ran.len()).is_equal_to(20);
}

#[wasm_bindgen_test]
async fn ssr_goldens_run_cases_mount_to_their_golden_markup() {
    let goldens = goldens().unwrap();
    let mut ran = Vec::new();
    let mut failures = Vec::new();
    for case in adapter_cases().unwrap() {
        if !RUN.contains(&case.name.as_str()) {
            continue;
        }
        yield_to_browser().await.unwrap();
        let golden = goldens.get(&case.name).and_then(|golden| golden.as_str());
        let Some(golden) = golden else {
            failures.push(format!("{}: no golden markup", case.at()));
            continue;
        };
        let read = read_adapter(&case).unwrap();
        if let Err(failure) = run_golden(&read, golden, &case.at()).await {
            failures.push(failure);
        }
        ran.push(case.name);
    }

    assert_that!(failures.join("\n\n")).is_empty();
    assert_that!(ran.len()).is_equal_to(20);
}

#[wasm_bindgen_test]
async fn accessibility_suite_run_cases_pass() {
    let mut ran = Vec::new();
    let mut failures = Vec::new();
    for case in accessibility_cases().unwrap() {
        if !RUN.contains(&case.name.as_str()) {
            continue;
        }
        yield_to_browser().await.unwrap();
        let read = read_accessibility(&case).unwrap();
        if let Err(failure) = run_accessibility(&read, &case.at()).await {
            failures.push(failure);
        }
        ran.push(case.name);
    }

    assert_that!(failures.join("\n\n")).is_empty();
    assert_that!(ran.len()).is_equal_to(6);
}
