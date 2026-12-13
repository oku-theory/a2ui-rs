//! TextField, Slider and DateTimeInput: a labelled control bound both ways through the host.
//!
//! A control writes on `input`, and not while an IME composes: the composition's end writes. The
//! model's echo sets the control's `value` only when it differs from what the control shows, so
//! typing keeps its focus and caret. The echo runs when the model's value changes, when a type or
//! a Slider's range changes (the browser may have sanitized the value), and after a write the runtime
//! refused, so the control never keeps showing what the model does not hold. It never runs while
//! an IME composes, and no other prop's change runs it, so a label update keeps a local edit.
//!
//! The control itself carries the node's `accessibility.label` as `aria-label`, which wins over
//! its visible `<label for>`, and points `aria-describedby` at the node's description and check
//! messages; a failed error check sets `aria-invalid` and `aria-errormessage` on it.

use a2ui_runtime::Prop;
use leptos::ev;
use leptos::html::{Input, Textarea};
use leptos::prelude::{
    AnyView, ClassAttribute, CustomAttribute, Effect, ElementChild, Get, GetUntracked,
    GlobalAttributes, IntoAny, LocalStorage, Memo, NodeRef, NodeRefAttribute, OnAttribute,
    SetValue, StoredValue, Track, WithValue, untrack,
};
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, Event, HtmlInputElement, HtmlTextAreaElement, InputEvent};
use serde_json::Value;

use super::{string, token, value};
use crate::error::Error;
use crate::frame::NodeCtx;

/// The TextField variants the catalog defines.
pub(crate) const TEXT_VARIANTS: [&str; 4] = ["longText", "number", "shortText", "obscured"];

/// How a control's value is read back and shown.
#[derive(Clone, Copy)]
struct Binding {
    ctx: NodeCtx,
    /// The model's value as the control shows it.
    shown: Memo<String>,
    /// The control's value as the model takes it, given the model's current value.
    read: fn(String, &str) -> Value,
    /// Runs on the control and the shown value after each echo and each input.
    after: fn(&Element, &str),
    /// The control an IME composition is under way on, if any: a control swapped out
    /// mid-composition never ends it, and the control that replaces it is not composing.
    composing: StoredValue<Option<Element>, LocalStorage>,
}

impl Binding {
    /// A binding of `ctx`'s `value`, shown as `shown` gives it.
    fn new(ctx: NodeCtx, shown: impl Fn() -> String + Send + Sync + 'static) -> Self {
        Self {
            ctx,
            shown: Memo::new(move |_| shown()),
            read: |text, _| Value::String(text),
            after: |_, _| {},
            composing: StoredValue::new_local(None),
        }
    }
}

/// Renders a TextField: a `textarea` for `longText`, else an `input` of the variant's type.
pub(crate) fn text_field(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let id = ctx.dom_id("control");
    let variant = Memo::new(move |_| token(ctx.prop("variant"), &TEXT_VARIANTS, "shortText"));
    let (line, area) = (NodeRef::<Input>::new(), NodeRef::<Textarea>::new());
    let binding = Binding::new(ctx, move || string(ctx.prop("value")));
    sync(
        move || line.get().map(Element::from),
        binding,
        move || variant.track(),
    );
    sync(
        move || area.get().map(Element::from),
        binding,
        move || variant.track(),
    );
    let placeholder = move || Some(string(ctx.prop("placeholder"))).filter(|text| !text.is_empty());
    let control_id = id.clone();
    let control = move || match variant.get() {
        "longText" => leptos::html::textarea()
            .attr("aria-label", move || ctx.label())
            .attr("aria-describedby", move || ctx.described_by())
            .attr("aria-invalid", move || ctx.aria_invalid())
            .attr("aria-errormessage", move || ctx.error_message())
            .id(control_id.clone())
            .attr("placeholder", placeholder)
            .node_ref(area)
            .on(ev::input, move |event| typed(binding, &event))
            .on(ev::compositionstart, move |event| started(binding, &event))
            .on(ev::compositionend, move |event| composed(binding, &event))
            .into_any(),
        variant => leptos::html::input()
            .attr("aria-label", move || ctx.label())
            .attr("aria-describedby", move || ctx.described_by())
            .attr("aria-invalid", move || ctx.aria_invalid())
            .attr("aria-errormessage", move || ctx.error_message())
            .id(control_id.clone())
            .attr("type", input_type(variant))
            .attr("placeholder", placeholder)
            .node_ref(line)
            .on(ev::input, move |event| typed(binding, &event))
            .on(ev::compositionstart, move |event| started(binding, &event))
            .on(ev::compositionend, move |event| composed(binding, &event))
            .into_any(),
    };
    Ok(field(ctx, "a2ui-text-field", id, control.into_any()))
}

/// The `input` type of a single-line TextField variant.
fn input_type(variant: &str) -> &'static str {
    match variant {
        "number" => "number",
        "obscured" => "password",
        _ => "text",
    }
}

/// Renders a Slider: an `input type="range"` with its range, its steps and its value as text.
///
/// `aria-valuetext` is the control's own value, set after each echo and each input, so it says
/// where the thumb is even when the browser clamped or snapped the model's value. An unset value
/// has none: the thumb's resting place is the browser's, not a value.
pub(crate) fn slider(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let id = ctx.dom_id("control");
    let line = NodeRef::<Input>::new();
    let number_prop = move |name: &str| value(ctx.prop(name)).as_ref().and_then(Value::as_f64);
    let binding = Binding {
        read: |text, _| number(text),
        after: |control, shown| {
            if let Some(line) = control.dyn_ref::<HtmlInputElement>() {
                // An unset Slider names no value text; the native range still exposes its
                // midpoint as its implicit aria-valuenow, which no attribute can withdraw.
                // Setting or removing an attribute on a live element does not fail.
                let _ = if shown.is_empty() {
                    line.remove_attribute("aria-valuetext")
                } else {
                    line.set_attribute("aria-valuetext", &line.value())
                };
            }
        },
        ..Binding::new(ctx, move || number_text(value(ctx.prop("value"))))
    };
    let range = Memo::new(move |_| {
        (
            number_text(value(ctx.prop("min"))),
            number_text(value(ctx.prop("max"))),
            number_text(value(ctx.prop("steps"))),
        )
    });
    sync(
        move || line.get().map(Element::from),
        binding,
        move || range.track(),
    );
    let control = leptos::html::input()
        .attr("aria-label", move || ctx.label())
        .attr("aria-describedby", move || ctx.described_by())
        .attr("aria-invalid", move || ctx.aria_invalid())
        .attr("aria-errormessage", move || ctx.error_message())
        .id(id.clone())
        .attr("type", "range")
        // The catalog's default `min` is 0, which the runtime does not fill in.
        .attr("min", move || {
            shown_number(number_prop("min").unwrap_or(0.0))
        })
        .attr("max", move || number_text(value(ctx.prop("max"))))
        .attr("step", move || {
            step(number_prop("min"), number_prop("max"), number_prop("steps"))
        })
        .node_ref(line)
        .on(ev::input, move |event| typed(binding, &event));
    Ok(field(ctx, "a2ui-slider", id, control.into_any()))
}

/// The `step` of a Slider: its range over its `steps`, or `any` without them.
fn step(min: Option<f64>, max: Option<f64>, steps: Option<f64>) -> String {
    let min = min.unwrap_or(0.0);
    match (steps.filter(|steps| *steps >= 1.0), max) {
        (Some(steps), Some(max)) if max > min => shown_number((max - min) / steps),
        _ => "any".to_owned(),
    }
}

/// The input type of a DateTimeInput: `date`, `time` or `datetime-local` by its enabled parts.
fn date_time_type(date: bool, time: bool) -> &'static str {
    match (date, time) {
        (true, false) => "date",
        (false, true) => "time",
        _ => "datetime-local",
    }
}

/// Renders a DateTimeInput: a `date`, `time` or `datetime-local` input by its enabled parts.
///
/// The catalog's bounds are RFC 3339, which may carry a zone offset; these inputs hold none, so
/// a bound or value shows its local part ([`local`]). The control writes its value back in the
/// model value's offset ([`zoned`]), so an edit keeps the zone the agent sent. No
/// `aria-valuetext`: these inputs have no ARIA role, so the attribute is not allowed on them.
pub(crate) fn date_time(ctx: &NodeCtx) -> Result<AnyView, Error> {
    let ctx = *ctx;
    let id = ctx.dom_id("control");
    let line = NodeRef::<Input>::new();
    let flag = move |name: &str| value(ctx.prop(name)) == Some(Value::Bool(true));
    let kind = Memo::new(move |_| date_time_type(flag("enableDate"), flag("enableTime")));
    let binding = Binding {
        read: |text, model| Value::String(zoned(&text, model)),
        ..Binding::new(ctx, move || {
            local(kind.get(), &string(ctx.prop("value")), Edge::Value)
        })
    };
    let bound = move |name: &'static str, edge| {
        Memo::new(move |_| {
            Some(local(kind.get(), &string(ctx.prop(name)), edge)).filter(|text| !text.is_empty())
        })
    };
    let (min, max) = (bound("min", Edge::Min), bound("max", Edge::Max));
    sync(
        move || line.get().map(Element::from),
        binding,
        move || kind.track(),
    );
    let control = leptos::html::input()
        .attr("aria-label", move || ctx.label())
        .attr("aria-describedby", move || ctx.described_by())
        .attr("aria-invalid", move || ctx.aria_invalid())
        .attr("aria-errormessage", move || ctx.error_message())
        .id(id.clone())
        .attr("type", move || kind.get())
        .attr("min", move || min.get())
        .attr("max", move || max.get())
        .node_ref(line)
        .on(ev::input, move |event| typed(binding, &event));
    Ok(field(ctx, "a2ui-date-time", id, control.into_any()))
}

/// What a DateTimeInput's text is: its value, or one of its bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    Value,
    Min,
    Max,
}

/// An ISO 8601 `text`'s date, its time without offset, and its offset (`Z`, `+hh:mm`), each
/// possibly empty.
fn parts(text: &str) -> (&str, &str, &str) {
    let (date, time) = match text.split_once(['T', 't']) {
        Some((date, time)) => (date, time),
        None if text.contains(':') => ("", text),
        None => (text, ""),
    };
    let at = time.find(['Z', 'z', '+', '-']).unwrap_or(time.len());
    (date, &time[..at], &time[at..])
}

/// The part of an ISO 8601 `text` an input of type `kind` holds: its date for `date`, its time for
/// `time`, both for `datetime-local`, any zone offset dropped. Empty text stays empty.
///
/// A `datetime-local` bound holding only a date covers that whole day; a value holding only a
/// date is no value such a control can show, so it shows empty.
fn local(kind: &str, text: &str, edge: Edge) -> String {
    let (date, time, _) = parts(text);
    match (kind, edge) {
        ("date", _) => date.to_owned(),
        ("time", Edge::Value) => whole_minute(time).to_owned(),
        ("time", _) => time.to_owned(),
        _ if date.is_empty() => String::new(),
        (_, Edge::Min) if time.is_empty() => format!("{date}T00:00"),
        (_, Edge::Max) if time.is_empty() => format!("{date}T23:59:59.999"),
        _ if time.is_empty() => String::new(),
        (_, Edge::Value) => format!("{date}T{}", whole_minute(time)),
        _ => format!("{date}T{time}"),
    }
}

/// `time` as a `time` or `datetime-local` control holds it: the browser drops zero seconds, so
/// the echo of a write [`zoned`] gave seconds compares equal and leaves a focused control alone.
fn whole_minute(time: &str) -> &str {
    time.strip_suffix(":00")
        .filter(|minute| minute.len() == 5)
        .unwrap_or(time)
}

/// The control's local `text` in the offset of the model's value `model`, so an edit keeps the
/// zone the agent sent. A `text` with a time gains the seconds RFC 3339 requires, which the
/// browser drops when they are zero; a `model` with no offset adds none, and a `text` with no
/// time stays as it is.
fn zoned(text: &str, model: &str) -> String {
    if !text.contains(':') {
        return text.to_owned();
    }
    let (_, _, offset) = parts(model);
    let seconds = if text.matches(':').count() == 1 {
        ":00"
    } else {
        ""
    };
    format!("{text}{seconds}{offset}")
}

/// Keeps the control `target` gives on `binding`'s value, re-checked when `shape` changes.
///
/// `shape` reads what makes the browser sanitize the value: a type, a bound, a step. An IME
/// composition holds the echo off: its end commits and echoes.
fn sync(
    target: impl Fn() -> Option<Element> + 'static,
    binding: Binding,
    shape: impl Fn() + 'static,
) {
    Effect::new(move |_| {
        shape();
        let shown = binding.shown.get();
        if let Some(control) = target()
            && binding
                .composing
                .with_value(|composing| composing.as_ref() != Some(&control))
        {
            echo(&control, &shown);
            (binding.after)(&control, &shown);
        }
    });
}

/// Sets `control`'s value to `shown` when it differs, so an unchanged value keeps the caret.
fn echo(control: &Element, shown: &str) {
    if let Some(line) = control.dyn_ref::<HtmlInputElement>()
        && line.value() != shown
    {
        line.set_value(shown);
    } else if let Some(area) = control.dyn_ref::<HtmlTextAreaElement>()
        && area.value() != shown
    {
        area.set_value(shown);
    }
}

/// The value `control` holds, empty for an element that is no input or textarea.
fn held(control: &Element) -> String {
    if let Some(line) = control.dyn_ref::<HtmlInputElement>() {
        line.value()
    } else if let Some(area) = control.dyn_ref::<HtmlTextAreaElement>() {
        area.value()
    } else {
        String::new()
    }
}

/// A `div` of class `class` holding the node's `label`, naming control `id`, and `control`.
fn field(ctx: NodeCtx, class: &'static str, id: String, control: AnyView) -> AnyView {
    let label = move || {
        let text = string(ctx.prop("label"));
        (!text.is_empty()).then(|| {
            leptos::html::label()
                .class("a2ui-field-label")
                .attr("for", id.clone())
                .child(text)
        })
    };
    leptos::html::div()
        .class(class)
        .attr("role", move || ctx.labelled().then_some("group"))
        .child(label)
        .child(control)
        .into_any()
}

/// Commits the control's value, unless an IME is composing: its composition's end commits.
fn typed(binding: Binding, event: &Event) {
    if event
        .dyn_ref::<InputEvent>()
        .is_some_and(InputEvent::is_composing)
    {
        return;
    }
    commit(binding, event);
}

/// Starts an IME composition on the event's control: its echo waits for the composition's end.
fn started(binding: Binding, event: &Event) {
    binding.composing.set_value(
        event
            .current_target()
            .and_then(|target| target.dyn_into().ok()),
    );
}

/// Ends an IME composition: the echo resumes, and the composed text commits.
fn composed(binding: Binding, event: &Event) {
    binding.composing.set_value(None);
    commit(binding, event);
}

/// Writes the control's value when the node's `value` is a writable binding, then echoes.
///
/// A literal `value` takes no write: the control edits locally and the model stays as sent. A
/// write the runtime refused leaves the model as it was, and the echo puts it back on show.
fn commit(binding: Binding, event: &Event) {
    let Some(control) = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
    else {
        return;
    };
    let model = untrack(|| binding.ctx.prop("value"));
    if let Some(Prop::Binding {
        write: Some(_),
        value,
        ..
    }) = model
    {
        let current = match value {
            Value::String(text) => text,
            _ => String::new(),
        };
        binding
            .ctx
            .write("value", (binding.read)(held(&control), &current));
        echo(&control, &binding.shown.get_untracked());
    }
    (binding.after)(&control, &binding.shown.get_untracked());
}

/// A range input's value as a JSON number: an integer when whole, else a float; `null` if
/// unparsed.
fn number(text: String) -> Value {
    let Ok(parsed) = text.parse::<f64>() else {
        return Value::Null;
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "whole and within ±2^53, so the cast is exact"
    )]
    let whole =
        (parsed.fract() == 0.0 && parsed.abs() <= 9_007_199_254_740_992.0).then_some(parsed as i64);
    match whole {
        Some(whole) => Value::from(whole),
        None => serde_json::Number::from_f64(parsed).map_or(Value::Null, Value::Number),
    }
}

/// A number's text as a control shows it; empty for anything else.
fn number_text(held: Option<Value>) -> String {
    match held {
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// `number` as an attribute shows it, `2` and not `2.0`; empty when it is not finite.
fn shown_number(number: f64) -> String {
    if number.is_finite() {
        number.to_string()
    } else {
        String::new()
    }
}

#[cfg(test)]
#[path = "field_tests.rs"]
mod tests;
