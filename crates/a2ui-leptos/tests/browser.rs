//! Browser checks, run by `just browser-test` in headless Chrome.
#![cfg(target_arch = "wasm32")]
#![expect(
    clippy::unwrap_used,
    reason = "a test file: clippy's test allowance misses #[wasm_bindgen_test] cases"
)]

use leptos::mount::mount_to;
use leptos::prelude::{ElementChild, IntoView, document};
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::HtmlElement;
use speculoos::prelude::*;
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
