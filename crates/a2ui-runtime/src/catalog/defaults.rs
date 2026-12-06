//! The `default`s of a function's `args` schema, filled at every depth.

use serde_json::{Map, Value};

use crate::bundle::pointer_of;

/// The `default` of property `name` of `schema`, if the schema declares one.
pub(super) fn property_default(document: &Value, schema: &Value, name: &str) -> Option<Value> {
    parts(document, schema)
        .into_iter()
        .filter_map(|part| part.get("properties")?.get(name))
        .find_map(|property| default_of(document, property))
}

/// The first `default` among the parts of `schema`.
fn default_of(document: &Value, schema: &Value) -> Option<Value> {
    parts(document, schema)
        .into_iter()
        .find_map(|part| part.get("default").cloned())
}

/// `schema` and every schema it reaches through `$ref` and `allOf`.
///
/// A catalog with a `$ref` cycle is refused at load, so the walk ends.
fn parts<'a>(document: &'a Value, schema: &'a Value) -> Vec<&'a Value> {
    let mut found = Vec::new();
    let mut pending = vec![schema];
    while let Some(part) = pending.pop() {
        found.push(part);
        let referenced = part
            .get("$ref")
            .and_then(Value::as_str)
            .and_then(pointer_of)
            .and_then(|pointer| document.pointer(&pointer));
        let members = part
            .get("allOf")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        // Pushed in reverse so the first member is popped first.
        let mut next: Vec<&Value> = referenced.into_iter().chain(members).collect();
        next.reverse();
        pending.extend(next);
    }
    found
}

/// Fills `schema`'s property defaults into `object`, then descends into its properties.
///
/// `document` resolves the local `$ref`s. A default applies to an object the value has, or
/// to one a parent's default supplied, so no parent is invented. A value that is not an
/// object (or an array, for `items`) is left to the schema check.
pub(super) fn fill(document: &Value, schema: &Value, object: &mut Map<String, Value>) {
    for part in parts(document, schema) {
        let Some(properties) = part.get("properties").and_then(Value::as_object) else {
            continue;
        };
        for (name, property) in properties {
            if !object.contains_key(name)
                && let Some(default) = default_of(document, property)
            {
                object.insert(name.clone(), default);
            }
            if let Some(value) = object.get_mut(name) {
                fill_value(document, property, value);
            }
        }
    }
}

/// Fills the defaults of `schema` into `value`, an object or an array of them.
fn fill_value(document: &Value, schema: &Value, value: &mut Value) {
    match value {
        Value::Object(object) => fill(document, schema, object),
        Value::Array(items) => {
            // Every part of an `allOf` applies, so each declares its own item defaults.
            for part in parts(document, schema) {
                for (index, item) in items.iter_mut().enumerate() {
                    let declared = part
                        .get("prefixItems")
                        .and_then(Value::as_array)
                        .and_then(|prefix| prefix.get(index))
                        .or_else(|| part.get("items").filter(|items| items.is_object()));
                    if let Some(declared) = declared {
                        fill_value(document, declared, item);
                    }
                }
            }
        }
        _ => {}
    }
}
