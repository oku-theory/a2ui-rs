//! CheckBox and ChoicePicker: native checkbox and radio controls bound two-way to the model.
//!
//! A change writes the controls' state through the runtime when the value is a bare data path; a
//! literal value takes no write, so the user's choice stays on the page. Each control's `checked`
//! follows the model, and is set again after a write so a refused one shows the model's state.
//! Exclusive options show only the model's first value; a multiple selection writes back, after
//! the checked options, the model's values that match no option, so none is lost unseen.
//! ChoicePicker is a `fieldset`, a `radiogroup` when its options exclude each other, whose
//! `legend` is its label; `filterable` adds a search box, named after the group, that hides the
//! options whose label does not contain its text. A failed error check sets `aria-invalid` and
//! `aria-errormessage` on the checkbox, or on the group, which the frame describes.

use a2ui_runtime::Prop;
use leptos::ev;
use leptos::html::{Div, Input};
use leptos::prelude::{
    AnyView, ClassAttribute, CollectView, CustomAttribute, ElementChild, Get, GetUntracked,
    GlobalAttributes, IntoAny, Memo, NodeRef, NodeRefAttribute, OnAttribute, PropAttribute,
    RwSignal, Set, With, WithUntracked, event_target_value, untrack,
};
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, HtmlInputElement};
use serde_json::Value;

use super::{string, token, value};
use crate::error::Error;
use crate::frame::NodeCtx;

/// The ChoicePicker variants; the first is the catalog's default.
const VARIANTS: [&str; 2] = ["mutuallyExclusive", "multipleSelection"];
/// The ChoicePicker display styles; the first is the catalog's default.
const STYLES: [&str; 2] = ["checkbox", "chips"];

/// Renders a CheckBox: a checkbox followed by its label.
pub(crate) fn check_box(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let id = ctx.dom_id("control");
    let control = NodeRef::<Input>::new();
    let checked = Memo::new(move |_| value(ctx.prop("value")) == Some(Value::Bool(true)));
    let label_for = id.clone();
    let label = move || {
        let text = string(ctx.prop("label"));
        (!text.is_empty()).then(|| {
            leptos::html::label()
                .class("a2ui-check-label")
                .attr("for", label_for.clone())
                .child(text)
        })
    };
    let toggled = move |_| {
        let Some(control) = control.get_untracked() else {
            return;
        };
        if writable(ctx) {
            ctx.write("value", Value::Bool(control.checked()));
            control.set_checked(checked.get_untracked());
        }
    };
    Ok(leptos::html::div()
        .class("a2ui-check-box")
        .child(
            leptos::html::input()
                .attr("type", "checkbox")
                .id(id)
                .attr("aria-label", move || ctx.label())
                .attr("aria-describedby", move || ctx.described_by())
                .attr("aria-invalid", move || ctx.aria_invalid())
                .attr("aria-errormessage", move || ctx.error_message())
                .prop("checked", move || checked.get())
                .node_ref(control)
                .on(ev::change, toggled),
        )
        .child(label)
        .into_any())
}

/// Renders a ChoicePicker: a group of radio or checkbox options, optionally filtered.
pub(crate) fn choice_picker(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let variant = Memo::new(move |_| token(ctx.prop("variant"), &VARIANTS, VARIANTS[0]));
    let chips = Memo::new(move |_| token(ctx.prop("displayStyle"), &STYLES, STYLES[0]) == "chips");
    let choices = Memo::new(move |_| options(ctx.prop("options")));
    let selected = Memo::new(move |_| {
        let mut values = chosen(ctx.prop("value"));
        if variant.get() == "mutuallyExclusive" {
            values.truncate(1);
        }
        values
    });
    let filter = RwSignal::new(String::new());
    let list = NodeRef::<Div>::new();
    let name = ctx.dom_id("choice");
    let kind = move || {
        if variant.get() == "multipleSelection" {
            "checkbox"
        } else {
            "radio"
        }
    };
    let changed = move |_| {
        let Some(list) = list.get_untracked() else {
            return;
        };
        if writable(ctx) {
            let mut values: Vec<String> = inputs(&list)
                .iter()
                .filter(|input| input.checked())
                .map(HtmlInputElement::value)
                .collect();
            if variant.get_untracked() == "multipleSelection" {
                let held = untrack(|| chosen(ctx.prop("value")));
                values.extend(choices.with_untracked(|choices| unmatched(held, choices)));
            }
            ctx.write("value", values.into_iter().map(Value::String).collect());
            selected.with_untracked(|selected| show(&list, selected));
        }
    };
    let items = move || {
        choices
            .get()
            .into_iter()
            .map(|(label, choice)| {
                let shown = label.clone();
                let held = choice.clone();
                leptos::html::label()
                    .class("a2ui-choice-option")
                    .attr("hidden", move || {
                        !filter.with(|filter| matches(filter, &shown))
                    })
                    .child(
                        leptos::html::input()
                            .attr("type", kind)
                            .attr("name", name.clone())
                            .attr("value", choice)
                            .prop("checked", move || {
                                selected.with(|list| list.contains(&held))
                            })
                            .on(ev::change, changed),
                    )
                    .child(leptos::html::span().child(label))
            })
            .collect_view()
    };
    let legend = move || {
        let text = string(ctx.prop("label"));
        (!text.is_empty()).then(|| leptos::html::legend().child(text))
    };
    let search = move || {
        (value(ctx.prop("filterable")) == Some(Value::Bool(true))).then(|| {
            leptos::html::input()
                .attr("type", "search")
                .class("a2ui-choice-filter")
                .attr("aria-label", move || {
                    ctx.label()
                        .or_else(|| Some(string(ctx.prop("label"))))
                        .filter(|name| !name.is_empty())
                })
                .on(ev::input, move |event| {
                    filter.set(event_target_value(&event))
                })
        })
    };
    Ok(leptos::html::fieldset()
        .class("a2ui-choice-picker")
        .class(("a2ui-choice-chips", move || chips.get()))
        .attr("role", move || {
            (variant.get() == "mutuallyExclusive").then_some("radiogroup")
        })
        .attr("aria-invalid", move || ctx.aria_invalid())
        .attr("aria-errormessage", move || ctx.error_message())
        .child(legend)
        .child(search)
        .child(
            leptos::html::div()
                .class("a2ui-choice-options")
                .node_ref(list)
                .child(items),
        )
        .into_any())
}

/// Whether `ctx`'s `value` is a bare data path, the only binding a control writes to.
fn writable(ctx: NodeCtx) -> bool {
    matches!(
        untrack(|| ctx.prop("value")),
        Some(Prop::Binding { write: Some(_), .. })
    )
}

/// The option inputs under `list`, in the order they are shown: each option's first child.
fn inputs(list: &Element) -> Vec<HtmlInputElement> {
    let mut found = Vec::new();
    let mut next = list.first_element_child();
    while let Some(option) = next {
        if let Some(input) = option
            .first_element_child()
            .and_then(|child| child.dyn_into::<HtmlInputElement>().ok())
        {
            found.push(input);
        }
        next = option.next_element_sibling();
    }
    found
}

/// Checks exactly the inputs under `list` whose value is in `selected`.
fn show(list: &Element, selected: &[String]) {
    for input in inputs(list) {
        input.set_checked(selected.contains(&input.value()));
    }
}

/// The `(label, value)` of each option `prop` lists; an option without a value is skipped.
fn options(prop: Option<Prop>) -> Vec<(String, String)> {
    let Some(Prop::List(items)) = prop else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|item| {
            let Prop::Object(fields) = item else {
                return None;
            };
            let field = |name: &str| {
                fields
                    .iter()
                    .find(|(key, _)| key == name)
                    .map(|(_, prop)| string(Some(prop.clone())))
            };
            Some((field("label").unwrap_or_default(), field("value")?))
        })
        .collect()
}

/// The option values `prop` selects: the strings of its list, whether bound or literal.
fn chosen(prop: Option<Prop>) -> Vec<String> {
    let items = match prop {
        Some(Prop::List(items)) => items
            .into_iter()
            .filter_map(|item| value(Some(item)))
            .collect(),
        other => match value(other) {
            Some(Value::Array(items)) => items,
            _ => Vec::new(),
        },
    };
    items
        .into_iter()
        .filter_map(|item| match item {
            Value::String(text) => Some(text),
            _ => None,
        })
        .collect()
}

/// The values of `held` that match none of `options`, in order.
fn unmatched(held: Vec<String>, options: &[(String, String)]) -> Vec<String> {
    held.into_iter()
        .filter(|value| !options.iter().any(|(_, option)| option == value))
        .collect()
}

/// Whether an option labelled `label` shows under the filter text `filter`: it contains the
/// trimmed text, ignoring case; an empty filter shows every option.
fn matches(filter: &str, label: &str) -> bool {
    let filter = filter.trim().to_lowercase();
    filter.is_empty() || label.to_lowercase().contains(&filter)
}

#[cfg(test)]
#[path = "choice_tests.rs"]
mod tests;
