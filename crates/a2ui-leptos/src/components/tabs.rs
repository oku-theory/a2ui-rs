//! Tabs: a `tablist` of tab buttons over one `tabpanel` holding the selected tab's child.
//!
//! The selection is the view's own state: the catalog gives it no property, so it starts on the
//! first tab and no agent sees it. Only the selected child is mounted. The tabs rove one
//! `tabindex`: Tab reaches the selected one, ArrowLeft and ArrowRight move the selection with
//! the focus and wrap, Home and End go to the first and last tab; a key held with a modifier is
//! left to the browser.

use a2ui_runtime::{NodeId, Prop};
use leptos::ev;
use leptos::prelude::{
    AnyView, ClassAttribute, CollectView, CustomAttribute, ElementChild, Get, GetUntracked,
    GlobalAttributes, IntoAny, Memo, OnAttribute, RwSignal, Set, With, WithUntracked, document,
};
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::HtmlElement;

use super::string;
use crate::error::Error;
use crate::frame::NodeCtx;

/// Renders a Tabs: its tab buttons, then the panel of the selected tab.
pub(crate) fn render(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let tabs = Memo::new(move |_| tabs(ctx.prop("tabs")));
    let selected = RwSignal::new(0_usize);
    // A selection past a shrunk list shows the last tab.
    let active = Memo::new(move |_| selected.get().min(tabs.with(Vec::len).saturating_sub(1)));
    let shown = Memo::new(move |_| tabs.with(|tabs| tabs.get(active.get()).and_then(|tab| tab.1)));
    let panel = ctx.dom_id("panel");
    let tab_id = move |index: usize| ctx.dom_id(&format!("tab-{index}"));
    let keyed = move |event: ev::KeyboardEvent| {
        // A modified key is the browser's or the platform's, Alt+ArrowLeft going back among them.
        if event.alt_key() || event.ctrl_key() || event.meta_key() || event.shift_key() {
            return;
        }
        let count = tabs.with_untracked(Vec::len);
        let Some(next) = moved(&event.key(), active.get_untracked(), count) else {
            return;
        };
        event.prevent_default();
        selected.set(next);
        if let Some(tab) = document()
            .get_element_by_id(&tab_id(next))
            .and_then(|tab| tab.dyn_into::<HtmlElement>().ok())
        {
            let _ = tab.focus();
        }
    };
    let controls = panel.clone();
    let buttons = move || {
        let controls = controls.clone();
        tabs.with(|tabs| {
            tabs.iter()
                .enumerate()
                .map(|(index, (title, _))| {
                    let current = move || active.get() == index;
                    leptos::html::button()
                        .attr("type", "button")
                        .attr("role", "tab")
                        .class("a2ui-tab")
                        .id(tab_id(index))
                        .attr("aria-controls", controls.clone())
                        .attr("aria-selected", move || current().to_string())
                        .attr("tabindex", move || if current() { "0" } else { "-1" })
                        .on(ev::click, move |_| selected.set(index))
                        .child(title.clone())
                })
                .collect_view()
        })
    };
    Ok(leptos::html::div()
        .class("a2ui-tabs")
        .attr("role", move || ctx.labelled().then_some("group"))
        .child(
            leptos::html::div()
                .class("a2ui-tabs-list")
                .attr("role", "tablist")
                .on(ev::keydown, keyed)
                .child(buttons),
        )
        .child(
            leptos::html::div()
                .class("a2ui-tabs-panel")
                .attr("role", "tabpanel")
                .id(panel)
                .attr("aria-labelledby", move || tab_id(active.get()))
                .attr("tabindex", "0")
                .child(move || shown.get().map(|node| ctx.child(node))),
        )
        .into_any())
}

/// The `(title, child)` of each tab `prop` lists, in order; an unresolved child is `None`.
fn tabs(prop: Option<Prop>) -> Vec<(String, Option<NodeId>)> {
    let Some(Prop::List(items)) = prop else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|item| {
            let Prop::Object(fields) = item else {
                return None;
            };
            let mut title = String::new();
            let mut child = None;
            for (key, prop) in fields {
                match (key.as_str(), prop) {
                    ("title", prop) => title = string(Some(prop)),
                    ("child", Prop::Node(node)) => child = Some(node),
                    _ => {}
                }
            }
            Some((title, child))
        })
        .collect()
}

/// The tab key `key` selects from tab `current` of `count`, or `None` for any other key.
fn moved(key: &str, current: usize, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match key {
        "ArrowRight" => Some((current + 1) % count),
        "ArrowLeft" => Some((current + count - 1) % count),
        "Home" => Some(0),
        "End" => Some(count - 1),
        _ => None,
    }
}

#[cfg(test)]
#[path = "tabs_tests.rs"]
mod tests;
