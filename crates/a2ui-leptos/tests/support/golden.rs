//! The server-render goldens: each run adapter case's markup once its leading messages are in.
//!
//! The native test renders the markup with `render_surface_to_html` and checks it against the
//! golden file; the browser test mounts the same messages and checks the live DOM against it. The
//! two paths meet in the file, so neither can drift from the other.

use serde_json::{Map, Value};

use super::runner::{AdapterCase, Op};

/// The golden file, relative to the crate.
pub const GOLDEN_PATH: &str = "tests/fixtures/ssr_goldens.json";
/// The golden file: run case name to its markup, ids without their mount index.
const GOLDEN_TEXT: &str = include_str!("../fixtures/ssr_goldens.json");

/// The golden file's markup per case name.
pub fn goldens() -> Result<Map<String, Value>, String> {
    serde_json::from_str(GOLDEN_TEXT).map_err(|error| format!("{GOLDEN_PATH}: {error}"))
}

/// The messages of `case`'s steps before its first other op: what the golden renders.
pub fn leading_messages(case: &AdapterCase) -> Vec<Value> {
    case.steps
        .iter()
        .map_while(|step| match &step.op {
            Op::ProcessMessages { messages } => Some(messages.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// `value` with each generated id's mount index, `a2ui-<digits>-`, written `a2ui-#-`.
///
/// The index is the surface's mount count on the page, which differs between two renders.
pub fn without_index(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find("a2ui-") {
        out.push_str(&rest[..at + 5]);
        rest = &rest[at + 5..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && rest[digits..].starts_with('-') {
            out.push('#');
            rest = &rest[digits..];
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
#[path = "golden_tests.rs"]
mod tests;
