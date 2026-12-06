use a2ui_runtime::FunctionRegistry;
use speculoos::prelude::*;

use super::*;

#[test]
fn bind_basic_function_without_an_implementation_fails_naming_it() {
    let catalog = catalog("c", &[], "t").unwrap();
    let mut empty = FunctionRegistry::new();

    let error = bind_basic(&mut empty, &catalog, "t").unwrap_err();

    assert_that!(error).contains("has no implementation to bind");
    assert_that!(error).contains("basic function '");
}

#[test]
fn bind_basic_leaves_a_function_the_case_defines_to_the_case() {
    let defined = declare("ask", "any", json!({"type": "object"}), None, None);
    let catalog = catalog("c", &[defined], "t").unwrap();
    let mut registry = basic_registry("t").unwrap();

    assert_that!(bind_basic(&mut registry, &catalog, "t")).is_ok();
    assert_that!(registry.implementation("c", "ask").is_none()).is_true();
}
