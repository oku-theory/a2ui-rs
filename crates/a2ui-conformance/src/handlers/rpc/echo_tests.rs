use speculoos::prelude::*;

use super::*;
use crate::handlers::harness::{self, declare};

fn declared(names: &[&str]) -> Vec<Declared> {
    names
        .iter()
        .map(|name| {
            declare(
                name,
                "any",
                json!({"type": "object"}),
                Some("rendererOrAgent"),
                None,
            )
        })
        .collect()
}

#[test]
fn bind_every_suite_function_registers_an_implementation() {
    let names = declared(&[
        "playMedia",
        "openExternalUrl",
        "echoArgs",
        "failingFunction",
        "internalStateReset",
        "syncState",
        "calculateTax",
    ]);
    let catalog = harness::catalog("c", &names, "at").unwrap();
    let mut registry = FunctionRegistry::new();
    assert_that!(bind(&mut registry, &catalog, &names, "at")).is_ok();
    for (name, _) in &names {
        assert_that!(registry.implementation("c", name).is_some()).is_true();
    }
}

#[test]
fn bind_function_without_implementation_fails_naming_it() {
    let names = declared(&["mystery"]);
    let catalog = harness::catalog("c", &names, "at").unwrap();
    let mut registry = FunctionRegistry::new();
    assert_that!(bind(&mut registry, &catalog, &names, "at"))
        .is_err()
        .matches(|message| message.contains("mystery"));
}
