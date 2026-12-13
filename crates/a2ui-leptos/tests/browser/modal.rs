//! Modal on a live page: the trigger opens a native modal dialog holding the content, closing
//! returns the focus, a removal closes first, and the dialog's name is inert.

use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{
    AddEventListenerOptions, Element, Event, EventInit, HtmlDialogElement, HtmlElement,
};
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::page::{Mounted, text};

/// A Modal `m` whose trigger is a Button `open` firing `opened`, holding a Text `body`, with
/// `extra` props.
async fn modal(extra: Value) -> Mounted {
    let mut modal = json!({"id": "m", "component": "Modal", "trigger": "open",
        "content": "body"});
    if let (Some(modal), Some(extra)) = (modal.as_object_mut(), extra.as_object()) {
        modal.extend(extra.clone());
    }
    Mounted::new(
        json!([{"id": "root", "component": "Column", "children": ["m"]},
               modal,
               {"id": "open", "component": "Button", "child": "label",
                "action": {"event": {"name": "opened"}}},
               text("label", json!("Open")), text("body", json!("Inside"))]),
        json!({}),
    )
    .await
}

fn dialog(page: &Mounted) -> HtmlDialogElement {
    page.node("m")
        .query_selector("dialog")
        .unwrap()
        .unwrap()
        .unchecked_into()
}

/// Presses the mouse on `target`, as a click starts.
fn press(target: &Element) {
    let init = EventInit::new();
    init.set_bubbles(true);
    let event = Event::new_with_event_init_dict("mousedown", &init).unwrap();
    target.dispatch_event(&event).unwrap();
}

async fn open(page: &Mounted) {
    page.node("open").unchecked_into::<HtmlElement>().click();
    leptos::task::tick().await;
}

/// Waits, up to a second, for the dialog's `close` event, which the page queues as a task, then
/// for its effects. Its listener is set when called, so call it before closing.
fn closing(dialog: &HtmlDialogElement) -> impl Future<Output = ()> + use<> {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let once = AddEventListenerOptions::new();
        once.set_once(true);
        dialog
            .add_event_listener_with_callback_and_add_event_listener_options(
                "close", &resolve, &once,
            )
            .unwrap();
        leptos::prelude::window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 1000)
            .unwrap();
    });
    async move {
        wasm_bindgen_futures::JsFuture::from(promise).await.unwrap();
        leptos::task::tick().await;
    }
}

/// Lets the page's queued tasks run: a click that closes nothing queues no `close`.
async fn settle() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        leptos::prelude::window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 0)
            .unwrap();
    });
    wasm_bindgen_futures::JsFuture::from(promise).await.unwrap();
    leptos::task::tick().await;
}

#[wasm_bindgen_test]
async fn modal_closed_mounts_only_its_trigger() {
    let page = modal(json!({})).await;

    assert_that!(dialog(&page).open()).is_false();
    assert_that!(page.has("[data-node=\"body\"]")).is_false();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn modal_trigger_click_fires_its_action_and_opens_the_dialog_on_the_content() {
    let page = modal(json!({})).await;

    open(&page).await;

    assert_that!(dialog(&page).open()).is_true();
    // Modal, not merely open: the rest of the page is inert behind it.
    assert_that!(dialog(&page).matches(":modal").unwrap()).is_true();
    assert_that!(page.node("body").text_content()).is_equal_to(Some("Inside".to_owned()));
    let names: Vec<Value> = page
        .sent
        .borrow()
        .iter()
        .filter_map(|message| message.pointer("/action/name").cloned())
        .collect();
    assert_that!(names).is_equal_to(vec![json!("opened")]);
    assert_that!(page.errors.borrow().clone()).is_empty();
}

#[wasm_bindgen_test]
async fn modal_close_unmounts_the_content_and_returns_the_focus_to_the_trigger() {
    let page = modal(json!({})).await;
    open(&page).await;

    // Escape and a backdrop click end in this `close`; an untrusted key event closes nothing.
    let closed = closing(&dialog(&page));
    dialog(&page).close();
    closed.await;

    assert_that!(page.has("[data-node=\"body\"]")).is_false();
    assert_that!(leptos::prelude::document().active_element()).is_equal_to(Some(page.node("open")));
}

#[wasm_bindgen_test]
async fn modal_backdrop_click_closes_and_a_click_inside_does_not() {
    let page = modal(json!({})).await;
    open(&page).await;

    press(&page.node("body"));
    page.node("body").unchecked_into::<HtmlElement>().click();
    settle().await;
    assert_that!(dialog(&page).open()).is_true();

    let closed = closing(&dialog(&page));
    press(&dialog(&page));
    dialog(&page).click();
    closed.await;
    assert_that!(dialog(&page).open()).is_false();
    assert_that!(page.has("[data-node=\"body\"]")).is_false();
}

#[wasm_bindgen_test]
async fn modal_drag_from_the_content_out_to_the_backdrop_keeps_it_open() {
    let page = modal(json!({})).await;
    open(&page).await;

    // The press lands in the content; the release outside clicks their common ancestor.
    press(&page.node("body"));
    dialog(&page).click();
    settle().await;

    assert_that!(dialog(&page).open()).is_true();
    assert_that!(page.has("[data-node=\"body\"]")).is_true();
}

#[wasm_bindgen_test]
async fn modal_removed_while_open_closes_its_dialog_first() {
    let page = modal(json!({})).await;
    open(&page).await;
    let held = dialog(&page);

    // A new type for the same id destroys the Modal's node; it keeps the trigger and content
    // reachable, as the runtime refuses an update that orphans a component.
    page.send(
        json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": [
        {"id": "m", "component": "Column", "children": ["open", "body"]}]}}),
    )
    .await;

    assert_that!(page.node("m").get_attribute("data-component"))
        .is_equal_to(Some("Column".to_owned()));
    assert_that!(page.has("dialog")).is_false();
    assert_that!(held.open()).is_false();
    assert_that!(page.errors.borrow().clone()).is_empty();
}

#[wasm_bindgen_test]
async fn modal_hostile_label_names_the_dialog_as_text() {
    let hostile = "<img src=x onerror=alert(1)>";
    let page = modal(json!({"accessibility": {"label": hostile}})).await;
    open(&page).await;

    assert_that!(dialog(&page).get_attribute("aria-label")).is_equal_to(Some(hostile.to_owned()));
    assert_that!(page.has("img")).is_false();
    assert_that!(page.node("m").get_attribute("role")).is_equal_to(Some("group".to_owned()));
}
