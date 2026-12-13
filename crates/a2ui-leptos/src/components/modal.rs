//! Modal: its trigger, and a native modal `dialog` holding its content while open.
//!
//! A click inside the trigger opens the dialog, after the trigger's own handler has run, so a
//! Button trigger fires its action too. The open state is the view's own: the catalog gives it
//! no property, so no agent sees or sets it. The content mounts only while the dialog is open.
//! Escape, or a click pressed and released on the backdrop, closes it; focus then returns to the
//! trigger. A Modal removed while open closes its dialog first, so the page leaves the modal
//! state; its listeners are gone by the `close` event that follows.

use leptos::ev;
use leptos::html::{Dialog, Span};
use leptos::prelude::{
    AnyView, ClassAttribute, CustomAttribute, ElementChild, Get, GetUntracked, IntoAny, NodeRef,
    NodeRefAttribute, OnAttribute, RwSignal, Set, on_cleanup,
};
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{EventTarget, HtmlElement};

use crate::error::Error;
use crate::frame::NodeCtx;

/// Renders a Modal: the trigger in a `span`, then the dialog.
pub(crate) fn render(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let open = RwSignal::new(false);
    let dialog = NodeRef::<Dialog>::new();
    let trigger = NodeRef::<Span>::new();
    let pressed = RwSignal::new(false);
    let opened = move |_| {
        open.set(true);
        // The content renders on the change above; the dialog opens on it, holding the focus.
        if let Some(dialog) = dialog.get_untracked()
            && !dialog.open()
        {
            let _ = dialog.show_modal();
        }
    };
    let closed = move |_| {
        open.set(false);
        if let Some(opener) = trigger
            .get_untracked()
            .and_then(|trigger| trigger.first_element_child())
            .and_then(|opener| opener.dyn_into::<HtmlElement>().ok())
        {
            let _ = opener.focus();
        }
    };
    // A press on the backdrop targets the dialog itself: its content fills it, padding and all.
    let on_backdrop = move |event: &ev::MouseEvent| {
        dialog.get_untracked().is_some_and(|dialog| {
            event.target().as_ref() == Some(dialog.unchecked_ref::<EventTarget>())
        })
    };
    let press = move |event: ev::MouseEvent| pressed.set(on_backdrop(&event));
    // A drag from the content out to the backdrop clicks the dialog too; only a press there counts.
    let backdrop = move |event: ev::MouseEvent| {
        if pressed.get_untracked()
            && on_backdrop(&event)
            && let Some(dialog) = dialog.get_untracked()
        {
            dialog.close();
        }
    };
    // The element itself is held: the `NodeRef` is gone by the time the owner cleans up.
    dialog.on_load(|element| {
        on_cleanup(move || {
            if element.open() {
                element.close();
            }
        });
    });
    Ok(leptos::html::div()
        .class("a2ui-modal")
        .attr("role", move || ctx.labelled().then_some("group"))
        .child(
            leptos::html::span()
                .class("a2ui-modal-trigger")
                .node_ref(trigger)
                .on(ev::click, opened)
                .child(ctx.children("trigger")),
        )
        .child(
            leptos::html::dialog()
                .class("a2ui-modal-dialog")
                .attr("aria-label", move || ctx.label())
                .node_ref(dialog)
                .on(ev::close, closed)
                .on(ev::mousedown, press)
                .on(ev::click, backdrop)
                .child(
                    leptos::html::div()
                        .class("a2ui-modal-content")
                        .child(move || open.get().then(|| ctx.children("content"))),
                ),
        )
        .into_any())
}
