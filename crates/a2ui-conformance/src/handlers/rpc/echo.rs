//! The implementations the `handle_rpc` suite binds to the functions its cases declare.

use a2ui_runtime::{Args, CallContext, Catalog, Error, FunctionRegistry};
use serde_json::{Value, json};

use crate::handlers::harness::Declared;

/// A function the suite declares: arguments and context in, a value out.
type Echo = fn(&Args, &mut CallContext<'_>) -> Result<Value, Error>;

/// Binds in `registry` an implementation for each of `declared` that `catalog` holds.
///
/// A name the table has no implementation for fails: a case would otherwise see it unbound.
pub fn bind(
    registry: &mut FunctionRegistry,
    catalog: &Catalog,
    declared: &[Declared],
    at: &str,
) -> Result<(), String> {
    for (name, _) in declared {
        let echo = implementation(name)
            .ok_or_else(|| format!("{at}: no implementation for the function '{name}'"))?;
        registry
            .register(catalog, name, echo)
            .map_err(|err| format!("{at}: '{name}' not bound: {err}"))?;
    }
    Ok(())
}

/// The implementation of the function called `name`, if the suite uses one.
fn implementation(name: &str) -> Option<Echo> {
    match name {
        "playMedia" => Some(|_, _| Ok(json!({"playing": true, "timestamp": 0}))),
        "openExternalUrl" => Some(|_, _| Ok(json!({"opened": true}))),
        "echoArgs" => Some(|args, _| Ok(Value::Object(args.clone()))),
        "failingFunction" => Some(|_, _| {
            Err(Error::function(
                "failingFunction",
                "the test function always fails",
            ))
        }),
        "internalStateReset" | "syncState" | "calculateTax" => Some(|_, _| Ok(Value::Null)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "echo_tests.rs"]
mod tests;
