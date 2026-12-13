//! DateTimeInput on a live page: its control by enabled parts, RFC 3339 values and bounds shown
//! without their offset, and edits written back in the model's offset.

use leptos::wasm_bindgen::JsCast;
use serde_json::json;
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::inputs::{control, input, model, type_in};
use crate::page::Mounted;

#[wasm_bindgen_test]
async fn date_time_input_picks_its_control_from_the_enabled_parts() {
    let page = Mounted::new(
        json!([
            {"id": "root", "component": "Column", "children": ["d", "t", "dt"]},
            {"id": "d", "component": "DateTimeInput", "label": "D", "enableDate": true,
             "value": {"@path": "/d"}, "min": "2025-01-01", "max": "2025-12-31"},
            {"id": "t", "component": "DateTimeInput", "label": "T", "enableTime": true,
             "value": "09:30"},
            {"id": "dt", "component": "DateTimeInput", "label": "DT", "enableDate": true,
             "enableTime": true, "value": "2025-06-15T09:30"},
        ]),
        json!({"d": "2025-06-15"}),
    )
    .await;

    let date = input(&page, "d");
    assert_that!(date.type_()).is_equal_to("date".to_owned());
    assert_that!(date.value()).is_equal_to("2025-06-15".to_owned());
    assert_that!(date.min()).is_equal_to("2025-01-01".to_owned());
    assert_that!(date.max()).is_equal_to("2025-12-31".to_owned());
    assert_that!(input(&page, "t").has_attribute("min")).is_false();
    assert_that!(input(&page, "t").has_attribute("max")).is_false();
    assert_that!(input(&page, "t").type_()).is_equal_to("time".to_owned());
    assert_that!(input(&page, "t").value()).is_equal_to("09:30".to_owned());
    assert_that!(input(&page, "dt").type_()).is_equal_to("datetime-local".to_owned());
    assert_that!(input(&page, "dt").value()).is_equal_to("2025-06-15T09:30".to_owned());

    type_in(&date.clone().unchecked_into(), "2025-07-01", false).await;

    assert_that!(model(&page, "d")).is_equal_to(json!("2025-07-01"));
    assert_that!(date.has_attribute("aria-valuetext")).is_false();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn date_time_input_shows_an_rfc_3339_time_without_its_offset() {
    let page = Mounted::new(
        json!([
            {"id": "root", "component": "Column", "children": ["t", "dt"]},
            {"id": "t", "component": "DateTimeInput", "label": "T", "enableTime": true,
             "value": {"@path": "/t"}, "min": "08:00:00Z", "max": "18:00:00+02:00"},
            {"id": "dt", "component": "DateTimeInput", "label": "DT", "enableDate": true,
             "enableTime": true, "value": "2025-06-15T09:30:00Z",
             "min": "2025-01-01T00:00:00Z"},
        ]),
        json!({"t": "09:30:00Z"}),
    )
    .await;

    let time = input(&page, "t");
    assert_that!(time.value()).is_equal_to("09:30".to_owned());
    assert_that!(time.min()).is_equal_to("08:00:00".to_owned());
    assert_that!(time.max()).is_equal_to("18:00:00".to_owned());
    let both = input(&page, "dt");
    // The browser drops a zero seconds field from a `datetime-local` value.
    assert_that!(both.value()).is_equal_to("2025-06-15T09:30".to_owned());
    assert_that!(both.min()).is_equal_to("2025-01-01T00:00:00".to_owned());
    assert_that!(*page.errors.borrow()).is_empty();
}

#[wasm_bindgen_test]
async fn date_time_input_writes_back_in_the_model_s_offset() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "DateTimeInput", "label": "T", "enableTime": true,
                "value": {"@path": "/t"}}]),
        json!({"t": "09:30:00+05:00"}),
    )
    .await;

    type_in(&control(&page, "root"), "10:15", false).await;

    assert_that!(model(&page, "t")).is_equal_to(json!("10:15:00+05:00"));
    assert_that!(input(&page, "root").value()).is_equal_to("10:15".to_owned());
    assert_that!(*page.errors.borrow()).is_empty();
}

#[wasm_bindgen_test]
async fn date_time_input_time_write_gains_seconds_and_leaves_the_control_as_typed() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "DateTimeInput", "label": "T", "enableTime": true,
                "value": {"@path": "/t"}}]),
        json!({"t": "09:30"}),
    )
    .await;
    let field = input(&page, "root");
    field.focus().unwrap();

    type_in(&control(&page, "root"), "10:15", false).await;

    assert_that!(model(&page, "t")).is_equal_to(json!("10:15:00"));
    // The echo of `10:15:00` compares equal to the control, so it is not set again.
    assert_that!(field.value()).is_equal_to("10:15".to_owned());
}

#[wasm_bindgen_test]
async fn date_time_input_date_bounds_cover_whole_days_on_a_date_time_control() {
    let page = Mounted::new(
        json!([{"id": "root", "component": "DateTimeInput", "label": "DT", "enableDate": true,
                "enableTime": true, "value": "2025-06-15T09:30",
                "min": "2025-01-01", "max": "2025-12-31"}]),
        json!({}),
    )
    .await;

    let control = input(&page, "root");
    assert_that!(control.min()).is_equal_to("2025-01-01T00:00".to_owned());
    assert_that!(control.max()).is_equal_to("2025-12-31T23:59:59.999".to_owned());
    assert_that!(*page.errors.borrow()).is_empty();
}
