#![expect(
    clippy::unwrap_used,
    reason = "a test file: clippy's test allowance misses #[wasm_bindgen_test] cases"
)]

use leptos::prelude::document;
use leptos::wasm_bindgen::JsCast;
use speculoos::prelude::*;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

use super::*;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test]
fn inject_structural_css_twice_adds_one_style_with_the_first_nonce() {
    inject_structural_css(Some("n0nce")).unwrap();
    inject_structural_css(Some("other")).unwrap();

    let styles = document()
        .query_selector_all("head > style[data-a2ui-structural]")
        .unwrap();
    assert_that!(styles.length()).is_equal_to(1);
    let style = styles
        .item(0)
        .unwrap()
        .dyn_into::<leptos::web_sys::Element>()
        .unwrap();
    assert_that!(style.get_attribute("nonce")).is_equal_to(Some("n0nce".to_owned()));
    assert_that!(style.text_content()).is_equal_to(Some(STRUCTURAL_CSS.to_owned()));
}
