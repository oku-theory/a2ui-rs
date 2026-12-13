#![expect(
    clippy::unwrap_used,
    reason = "a test file: clippy's test allowance misses #[wasm_bindgen_test] cases"
)]

use std::cell::RefCell;
use std::rc::Rc;

use a2ui_runtime::{AgentMessage, Catalog, MessageLimits, Prop, ValidationRules};
use leptos::prelude::{
    ClassAttribute, ElementChild, Get, GlobalAttributes, IntoAny, RwSignal, Set, document,
};
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, HtmlElement};
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

use crate::{Error, ErrorKind, Host, HostBuilder, NodeCtx, RendererRegistry, UnmountHandle};

wasm_bindgen_test_configure!(run_in_browser);

const BADGES: &str = "https://example.com/catalogs/badges/v1/catalog.json";

/// The text a `Text` node shows: its `text` value, or nothing.
fn text(ctx: &NodeCtx) -> String {
    match ctx.prop("text") {
        Some(Prop::Binding { value, .. } | Prop::Plain(value)) => {
            value.as_str().unwrap_or_default().to_owned()
        }
        _ => String::new(),
    }
}

/// Columns and cards as `div`s, texts as `p`, dividers as a focusable `button`.
fn registry() -> RendererRegistry {
    RendererRegistry::new()
        .with("Card", |ctx| {
            Ok(leptos::html::div()
                .class("a2ui-card")
                .child(ctx.children("child"))
                .into_any())
        })
        .with("Column", |ctx| {
            Ok(leptos::html::div()
                .class("a2ui-column")
                .child(ctx.children("children"))
                .into_any())
        })
        .with("Text", |ctx| {
            let ctx = *ctx;
            Ok(leptos::html::p().child(move || text(&ctx)).into_any())
        })
        .with("Divider", |ctx| {
            Ok(leptos::html::button()
                .id(ctx.dom_id("button"))
                .child("Go")
                .into_any())
        })
}

/// A host on the basic catalog, recording what it sends and the kinds it reports.
struct Rig {
    host: Host,
    sent: Rc<RefCell<Vec<String>>>,
    errors: Rc<RefCell<Vec<ErrorKind>>>,
}

fn rig(builder: impl FnOnce(HostBuilder) -> HostBuilder) -> Rig {
    let sent = Rc::new(RefCell::new(Vec::new()));
    let errors = Rc::new(RefCell::new(Vec::new()));
    let (outbound, reported) = (Rc::clone(&sent), Rc::clone(&errors));
    let host = builder(Host::builder(a2ui_catalog_basic::fresh_catalog().unwrap()))
        .on_outbound(move |message| outbound.borrow_mut().push(message.to_json().to_string()))
        .on_error(move |error: &Error| reported.borrow_mut().push(error.kind()))
        .build()
        .unwrap();
    Rig { host, sent, errors }
}

fn message(value: Value) -> AgentMessage {
    AgentMessage::from_json(&value, &MessageLimits::default()).unwrap()
}

/// Surface `surface` of `components`, with `/a` set to `A`.
fn create(surface: &str, components: Value) -> AgentMessage {
    message(json!({"version": "1.0", "createSurface": {
        "surfaceId": surface, "catalogId": a2ui_catalog_basic::CATALOG_ID,
        "dataModel": {"a": "A"}, "components": components}}))
}

fn update(components: Value) -> AgentMessage {
    message(json!({"version": "1.0", "updateComponents": {
        "surfaceId": "s", "components": components}}))
}

/// A fresh element at the end of `<body>`.
fn container() -> HtmlElement {
    let element = document()
        .create_element("div")
        .unwrap()
        .unchecked_into::<HtmlElement>();
    document().body().unwrap().append_child(&element).unwrap();
    element
}

/// Handles `message`, then lets the render effects run.
async fn handled(host: &Host, message: AgentMessage) {
    host.handle(message).unwrap();
    leptos::task::tick().await;
}

/// Mounts surface `s` of `components` in a fresh container.
async fn mounted(rig: &Rig, components: Value) -> (HtmlElement, UnmountHandle) {
    let parent = container();
    let handle = rig.host.mount_surface("s", &parent).unwrap();
    handled(&rig.host, create("s", components)).await;
    (parent, handle)
}

fn find(parent: &HtmlElement, selector: &str) -> Element {
    parent
        .query_selector(selector)
        .unwrap()
        .unwrap_or_else(|| panic!("no {selector} in {}", parent.outer_html()))
}

/// Each child element of the node `node`'s element: its tag and its text.
fn children(parent: &HtmlElement, node: &str) -> Vec<(String, String)> {
    let element = find(parent, &format!("[data-node='{node}']"));
    let list = element.children();
    (0..list.length())
        .filter_map(|index| list.item(index))
        .map(|child| (child.local_name(), child.text_content().unwrap_or_default()))
        .collect()
}

fn pair(tag: &str, text: &str) -> (String, String) {
    (tag.to_owned(), text.to_owned())
}

fn column(children: Value) -> Value {
    json!({"id": "root", "component": "Column", "children": children})
}

/// A card whose child `child` has not arrived.
fn card(child: &str) -> Value {
    json!([{"id": "root", "component": "Card", "child": child}])
}

fn focused() -> Option<Element> {
    document().active_element()
}

#[wasm_bindgen_test]
async fn frame_children_render_in_declared_order_with_data_attributes() {
    let rig = rig(|builder| builder.registry(registry()));
    let (parent, _handle) = mounted(
        &rig,
        json!([column(json!(["b", "a"])),
            {"id": "a", "component": "Text", "text": {"@path": "/a"}},
            {"id": "b", "component": "Text", "text": "B"}]),
    )
    .await;

    let root = find(&parent, ".a2ui-surface > div");
    assert_that!(root.get_attribute("data-node")).is_equal_to(Some("root".to_owned()));
    assert_that!(root.get_attribute("data-component")).is_equal_to(Some("Column".to_owned()));
    assert_that!(root.get_attribute("data-state")).is_equal_to(Some("resolved".to_owned()));
    assert_that!(children(&parent, "root")).is_equal_to(vec![pair("p", "B"), pair("p", "A")]);
}

#[wasm_bindgen_test]
async fn frame_unrelated_update_keeps_element_and_focus() {
    let rig = rig(|builder| builder.registry(registry()));
    let (parent, _handle) = mounted(
        &rig,
        json!([column(json!(["a", "d"])),
            {"id": "a", "component": "Text", "text": {"@path": "/a"}},
            {"id": "d", "component": "Divider"}]),
    )
    .await;
    let button = find(&parent, "button").unchecked_into::<HtmlElement>();
    button.focus().unwrap();

    let write = json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/a", "value": "A2"}});
    handled(&rig.host, message(write)).await;

    assert_that!(children(&parent, "root"))
        .is_equal_to(vec![pair("p", "A2"), pair("button", "Go")]);
    assert_that!(find(&parent, "button").is_same_node(Some(&button))).is_true();
    assert_that!(focused().is_some_and(|element| element.is_same_node(Some(&button)))).is_true();
}

#[wasm_bindgen_test]
async fn frame_children_list_change_keeps_existing_elements_and_focus() {
    let rig = rig(|builder| builder.registry(registry()));
    let (parent, _handle) = mounted(
        &rig,
        json!([column(json!(["a", "d"])),
            {"id": "a", "component": "Text", "text": "A"},
            {"id": "d", "component": "Divider"}]),
    )
    .await;
    let text = find(&parent, "p");
    let button = find(&parent, "button").unchecked_into::<HtmlElement>();
    button.focus().unwrap();

    let changed = json!([column(json!(["a", "c", "d"])),
        {"id": "c", "component": "Text", "text": "C"}]);
    handled(&rig.host, update(changed)).await;

    assert_that!(children(&parent, "root")).is_equal_to(vec![
        pair("p", "A"),
        pair("p", "C"),
        pair("button", "Go"),
    ]);
    assert_that!(find(&parent, "p").is_same_node(Some(&text))).is_true();
    assert_that!(find(&parent, "button").is_same_node(Some(&button))).is_true();
    assert_that!(focused().is_some_and(|element| element.is_same_node(Some(&button)))).is_true();
}

#[wasm_bindgen_test]
async fn frame_pending_child_is_replaced_in_place_under_the_same_parent() {
    let rules = ValidationRules::strict().allow_dangling_references(true);
    let rig = rig(|builder| builder.registry(registry()).rules(rules));
    let (parent, _handle) = mounted(&rig, card("late")).await;
    let root = find(&parent, "[data-node='root']");
    let pending = find(&parent, "[data-node='late']");
    assert_that!(pending.local_name()).is_equal_to("span".to_owned());
    assert_that!(pending.class_name()).is_equal_to("a2ui-pending".to_owned());
    assert_that!(pending.get_attribute("data-state")).is_equal_to(Some("pending".to_owned()));
    assert_that!(pending.has_attribute("hidden")).is_true();

    handled(
        &rig.host,
        update(json!([{"id": "late", "component": "Text", "text": "L"}])),
    )
    .await;

    assert_that!(find(&parent, "[data-node='root']").is_same_node(Some(&root))).is_true();
    assert_that!(children(&parent, "root")).is_equal_to(vec![pair("p", "L")]);
}

#[wasm_bindgen_test]
async fn frame_unknown_type_renders_hidden_fallback_and_sends_the_error() {
    let rules = ValidationRules::strict()
        .allow_dangling_references(true)
        .allow_unknown_elements(true);
    let rig = rig(|builder| builder.registry(registry()).rules(rules));
    let (parent, _handle) = mounted(&rig, card("x")).await;
    handled(
        &rig.host,
        update(json!([{"id": "x", "component": "Bogus", "label": "Hi"}])),
    )
    .await;

    let fallback = find(&parent, "[data-node='x']");
    assert_that!(fallback.get_attribute("data-state")).is_equal_to(Some("unknown-type".to_owned()));
    assert_that!(fallback.has_attribute("hidden")).is_true();
    let sent = rig.sent.borrow().clone();
    assert_that!(
        sent.iter()
            .any(|text| text.contains("UNKNOWN_COMPONENT_TYPE"))
    )
    .is_true();
}

#[wasm_bindgen_test]
async fn frame_renderer_error_renders_fallback_and_reports_render() {
    let failing = registry().with("Text", |ctx| Err(Error::render(ctx.node(), "boom")));
    let rig = rig(|builder| builder.registry(failing));
    let (parent, _handle) = mounted(
        &rig,
        json!([column(json!(["a"])), {"id": "a", "component": "Text", "text": "A"}]),
    )
    .await;

    let fallback = find(&parent, "[data-node='a']");
    assert_that!(fallback.get_attribute("data-state")).is_equal_to(Some("render-error".to_owned()));
    assert_that!(fallback.get_attribute("data-component")).is_equal_to(Some("Text".to_owned()));
    assert_that!(fallback.has_attribute("hidden")).is_true();
    assert_that!(rig.errors.borrow().clone()).is_equal_to(vec![ErrorKind::Render]);
}

#[wasm_bindgen_test]
async fn frame_missing_renderer_renders_fallback_and_reports_no_renderer() {
    let rig = rig(|builder| builder);
    let (parent, _handle) = mounted(&rig, json!([{"id": "root", "component": "Divider"}])).await;

    let fallback = find(&parent, "[data-node='root']");
    assert_that!(fallback.get_attribute("data-state")).is_equal_to(Some("render-error".to_owned()));
    assert_that!(rig.errors.borrow().clone()).is_equal_to(vec![ErrorKind::NoRenderer]);
}

#[wasm_bindgen_test]
async fn registry_second_registration_overrides_the_first() {
    let heading = registry().with("Text", |ctx| {
        let ctx = *ctx;
        Ok(leptos::html::h2().child(move || text(&ctx)).into_any())
    });
    let rig = rig(|builder| builder.registry(heading));
    let (parent, _handle) = mounted(
        &rig,
        json!([column(json!(["a"])), {"id": "a", "component": "Text", "text": "A"}]),
    )
    .await;

    assert_that!(children(&parent, "root")).is_equal_to(vec![pair("h2", "A")]);
}

#[wasm_bindgen_test]
async fn frame_second_catalog_component_renders_with_its_renderer() {
    let document = json!({"catalogId": BADGES, "protocolVersion": "1.0", "components": {
        "StatusBadge": {"type": "object", "properties": {
            "component": {"const": "StatusBadge"}, "badgeText": {"type": "string"}},
            "required": ["component", "badgeText"]}}});
    let badges = Catalog::from_json(&document, None, None).unwrap();
    let with_badge = registry().with("StatusBadge", |ctx| {
        let ctx = *ctx;
        Ok(leptos::html::span()
            .class("badge")
            .child(move || match ctx.prop("badgeText") {
                Some(Prop::Binding { value, .. } | Prop::Plain(value)) => {
                    value.as_str().unwrap_or_default().to_owned()
                }
                _ => String::new(),
            })
            .into_any())
    });
    let rig = rig(|builder| builder.catalog(badges).registry(with_badge));
    let (parent, _handle) = mounted(
        &rig,
        json!([column(json!(["t", "b"])),
            {"id": "t", "component": "Text", "text": "System Status"},
            {"id": "b", "component": "StatusBadge", "catalogId": BADGES,
                "badgeText": "Operational"}]),
    )
    .await;

    assert_that!(children(&parent, "root")).is_equal_to(vec![
        pair("p", "System Status"),
        pair("span", "Operational"),
    ]);
}

#[wasm_bindgen_test]
async fn mount_after_the_surface_exists_renders_its_root() {
    let rig = rig(|builder| builder.registry(registry()));
    rig.host
        .handle(create("s", json!([{"id": "root", "component": "Divider"}])))
        .unwrap();
    let parent = container();

    let _handle = rig.host.mount_surface("s", &parent).unwrap();
    leptos::task::tick().await;

    assert_that!(find(&parent, "button").get_attribute("data-node"))
        .is_equal_to(Some("root".to_owned()));
}

#[wasm_bindgen_test]
async fn unmount_removes_the_view_and_the_watchers() {
    let rig = rig(|builder| builder.registry(registry()));
    let (parent, handle) = mounted(
        &rig,
        json!([column(json!(["a"])),
            {"id": "a", "component": "Text", "text": {"@path": "/a"}}]),
    )
    .await;
    assert_that!(parent.child_element_count()).is_equal_to(1);
    assert_that!(rig.host.live_watchers()).is_greater_than(0);

    drop(handle);
    leptos::task::tick().await;

    assert_that!(parent.child_element_count()).is_equal_to(0);
    assert_that!(rig.host.live_watchers()).is_equal_to(0);
}

#[wasm_bindgen_test]
async fn dom_id_differs_between_two_mounted_surfaces() {
    let rig = rig(|builder| builder.registry(registry()));
    let divider = json!([{"id": "root", "component": "Divider"}]);
    let (first, _one) = mounted(&rig, divider.clone()).await;
    let second = container();
    let _two = rig.host.mount_surface("t", &second).unwrap();
    handled(&rig.host, create("t", divider)).await;

    let ids = [&first, &second].map(|parent| find(parent, "button").id());
    let parts: Vec<Vec<&str>> = ids.iter().map(|id| id.split('-').collect()).collect();

    assert_that!(parts[0].len()).is_equal_to(4);
    assert_that!(parts[0][0]).is_equal_to("a2ui");
    assert_that!(parts[0][3]).is_equal_to("button");
    assert_that!(parts[0][1]).is_not_equal_to(parts[1][1]);
}

#[wasm_bindgen_test]
async fn frame_reordered_children_keep_their_elements() {
    let rig = rig(|builder| builder.registry(registry()));
    let (parent, _handle) = mounted(
        &rig,
        json!([column(json!(["a", "b"])),
            {"id": "a", "component": "Text", "text": "A"},
            {"id": "b", "component": "Text", "text": "B"}]),
    )
    .await;
    let [a, b] = ["a", "b"].map(|node| find(&parent, &format!("[data-node='{node}']")));

    handled(&rig.host, update(json!([column(json!(["b", "a"]))]))).await;

    assert_that!(children(&parent, "root")).is_equal_to(vec![pair("p", "B"), pair("p", "A")]);
    assert_that!(find(&parent, "[data-node='a']").is_same_node(Some(&a))).is_true();
    assert_that!(find(&parent, "[data-node='b']").is_same_node(Some(&b))).is_true();
}

#[wasm_bindgen_test]
async fn frame_renderer_runs_once_even_when_it_reads_a_prop_eagerly() {
    let calls = Rc::new(RefCell::new(0));
    let counted = Rc::clone(&calls);
    let eager = registry().with("Text", move |ctx| {
        *counted.borrow_mut() += 1;
        Ok(leptos::html::p().child(text(ctx)).into_any())
    });
    let rig = rig(|builder| builder.registry(eager));
    let (parent, _handle) = mounted(
        &rig,
        json!([{"id": "root", "component": "Text", "text": {"@path": "/a"}}]),
    )
    .await;
    let element = find(&parent, "p");

    let write = json!({"version": "1.0", "updateDataModel": {
        "surfaceId": "s", "path": "/a", "value": "A2"}});
    handled(&rig.host, message(write)).await;

    assert_that!(*calls.borrow()).is_equal_to(1);
    assert_that!(find(&parent, "p").is_same_node(Some(&element))).is_true();
}

#[wasm_bindgen_test]
async fn frame_child_listed_twice_renders_each_occurrence() {
    let rig = rig(|builder| builder.registry(registry()));
    let (parent, _handle) = mounted(
        &rig,
        json!([column(json!(["a", "b", "a"])),
            {"id": "a", "component": "Text", "text": "A"},
            {"id": "b", "component": "Text", "text": "B"}]),
    )
    .await;

    let first = children(&parent, "root");
    handled(&rig.host, update(json!([column(json!(["b", "a", "b"]))]))).await;

    assert_that!(first).is_equal_to(vec![pair("p", "A"), pair("p", "B"), pair("p", "A")]);
    assert_that!(children(&parent, "root")).is_equal_to(vec![
        pair("p", "B"),
        pair("p", "A"),
        pair("p", "B"),
    ]);
}

#[wasm_bindgen_test]
async fn frame_error_callback_reading_a_signal_does_not_rerender_the_surface() {
    let mode = RwSignal::new(0);
    let errors = Rc::new(RefCell::new(0));
    let counted = Rc::clone(&errors);
    let failing = registry().with("Text", |ctx| Err(Error::render(ctx.node(), "boom")));
    let host = Host::builder(a2ui_catalog_basic::fresh_catalog().unwrap())
        .registry(failing)
        .on_outbound(|_| {})
        .on_error(move |_| *counted.borrow_mut() += mode.get())
        .build()
        .unwrap();
    let parent = container();
    let _handle = host.mount_surface("s", &parent).unwrap();
    mode.set(1);
    handled(
        &host,
        create(
            "s",
            json!([{"id": "root", "component": "Text", "text": "A"}]),
        ),
    )
    .await;
    assert_that!(*errors.borrow()).is_equal_to(1);

    mode.set(2);
    leptos::task::tick().await;

    assert_that!(*errors.borrow()).is_equal_to(1);
}
