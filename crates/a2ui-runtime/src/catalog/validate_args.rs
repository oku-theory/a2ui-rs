//! The arguments of a declared function: defaults filled, then checked against its schema.

use std::sync::{Arc, OnceLock};

use jsonschema::Validator;
use serde_json::Value;

use super::FunctionDef;
use crate::bundle::local_ref;
use crate::error::{Error, SchemaBuildSnafu};
use crate::function::Args;
use crate::validator::{build, check};

/// The `args` schema of one function, compiled the first time it judges a call.
pub(super) struct ArgsSchema {
    /// The function's document, rooted at its `args` schema.
    document: Value,
    /// The schema's top-level `default`s, by property name, in schema order.
    defaults: Vec<(String, Value)>,
    /// The property names the schema requires.
    required: Vec<String>,
    /// The compiled schema, or the build message, set by the first call.
    validator: OnceLock<Result<Validator, String>>,
}

impl std::fmt::Debug for ArgsSchema {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ArgsSchema")
            .field("defaults", &self.defaults)
            .finish_non_exhaustive()
    }
}

impl ArgsSchema {
    /// The `args` schema of function `name`, if `schema` declares one.
    ///
    /// `call` is the pruned document of the whole function, which holds `schema` under
    /// `/functions/<name>`; this document is the same one rooted at the `args` property.
    pub(super) fn of(name: &str, schema: &Value, call: &Value) -> Option<Arc<Self>> {
        let args = schema.pointer("/properties/args")?;
        let defaults = args
            .get("properties")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(property, declared)| {
                declared
                    .get("default")
                    .map(|default| (property.clone(), default.clone()))
            })
            .collect();
        let required = args
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect();
        let mut document = call.clone();
        if let Some(root) = document.as_object_mut() {
            root.insert(
                "$ref".to_owned(),
                Value::from(local_ref(&format!("/functions/{name}/properties/args"))),
            );
        }
        Some(Arc::new(Self {
            document,
            defaults,
            required,
            validator: OnceLock::new(),
        }))
    }

    /// The compiled schema, built on first use.
    fn validator(&self) -> Result<&Validator, Error> {
        self.validator
            .get_or_init(|| {
                #[cfg(test)]
                COMPILES.with(|count| count.set(count.get() + 1));
                build(&self.document)
            })
            .as_ref()
            .map_err(|message| {
                SchemaBuildSnafu {
                    message: message.as_str(),
                }
                .build()
                .into()
            })
    }
}

impl FunctionDef {
    /// The arguments with the schema's top-level defaults filled, once they match the schema.
    ///
    /// A function declaring no `args` schema accepts any object. Only the `default` written
    /// directly on a property of the `args` schema applies, never one of a nested object or
    /// behind a `$ref`. Defaults fill before the check, so a required property with a default
    /// is never missing; an explicit `null` is kept and checked. The error is the first
    /// violation, its text escaped.
    ///
    /// # Errors
    ///
    /// A validation error for the first violation of the schema, naming its instance path.
    pub fn validate_args(&self, args: &Args) -> Result<Args, Error> {
        let Some(schema) = &self.args else {
            return Ok(args.clone());
        };
        let mut filled = args.clone();
        for (property, default) in &schema.defaults {
            filled
                .entry(property.clone())
                .or_insert_with(|| default.clone());
        }
        check(schema.validator()?, &Value::Object(filled.clone()))?;
        Ok(filled)
    }
}

impl FunctionDef {
    /// The first property the `args` schema requires that `args` lacks, defaults counted.
    ///
    /// A declared function a renderer runs locally is not checked against the whole schema, as
    /// its implementation coerces what it is given; a missing required argument is never coerced.
    pub fn missing_argument(&self, args: &Args) -> Option<&str> {
        let schema = self.args.as_ref()?;
        schema
            .required
            .iter()
            .find(|name| {
                !args.contains_key(name.as_str())
                    && !schema
                        .defaults
                        .iter()
                        .any(|(property, _)| property == *name)
            })
            .map(String::as_str)
    }
}

// Compiles happen on the calling thread, so the tests count on theirs.
#[cfg(test)]
thread_local! {
    /// How many `args` schemas this thread has compiled.
    static COMPILES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many `args` schemas this thread has compiled so far.
#[cfg(test)]
pub(super) fn compiles() -> usize {
    COMPILES.with(std::cell::Cell::get)
}

#[cfg(test)]
#[path = "validate_args_tests.rs"]
mod tests;
