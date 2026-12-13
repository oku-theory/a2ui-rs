use leptos::prelude::IntoAny;
use speculoos::prelude::*;

use super::*;

#[test]
fn registry_register_then_contains_kind() {
    let mut registry = RendererRegistry::new();
    registry.register("Text", |_| Ok(().into_any()));
    assert_that!(registry.contains("Text")).is_true();
    assert_that!(registry.contains("Row")).is_false();
}

#[test]
fn registry_debug_lists_kinds_sorted() {
    let registry = RendererRegistry::new()
        .with("Text", |_| Ok(().into_any()))
        .with("Column", |_| Ok(().into_any()));
    assert_that!(format!("{registry:?}"))
        .is_equal_to(r#"RendererRegistry { kinds: ["Column", "Text"] }"#.to_owned());
}
