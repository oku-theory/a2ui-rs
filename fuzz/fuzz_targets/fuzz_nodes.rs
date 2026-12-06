//! Fuzzes a node-resolving `MessageProcessor` with a sequence of arbitrary messages.
//!
//! Input: messages as JSON text, joined by NUL. The input's length picks the rules (odd is
//! strict, even permissive). Each message that parses is applied, a refusal included. After
//! each one the tree of every surface must be what its surface says (`a2ui_fuzz::node_tree`:
//! every child held, no node twice, state matching the components, a root node when there is a
//! root). Two processors take the input in lockstep and must give the same errors and trees at
//! every message, which finds nondeterminism only. A stale prop after an incremental refresh is
//! not seen here: `processor/fresh_tests.rs` compares a refreshed tree with one built anew, on
//! fixed scenarios. Only `handle` is driven; `write`, `invoke` and settlement are not. A panic or
//! a hang is the finding.

#![no_main]

use a2ui_fuzz::{fields, node_processor, node_tree};
use a2ui_runtime::{AgentMessage, MessageLimits, MessageProcessor, ValidationRules};
use libfuzzer_sys::fuzz_target;
use serde_json::Value;

/// The `surfaceId` of each message's body, first seen first.
fn surface_ids(texts: &[&str]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for text in texts {
        let Ok(Value::Object(message)) = serde_json::from_str::<Value>(text) else {
            continue;
        };
        let id = message
            .values()
            .find_map(|body| body.get("surfaceId")?.as_str().map(str::to_owned));
        if let Some(id) = id.filter(|id| !ids.contains(id)) {
            ids.push(id);
        }
    }
    ids
}

fuzz_target!(|data: &[u8]| {
    let Some(parts) = fields(data) else {
        return;
    };
    let rules = if data.len() % 2 == 1 {
        ValidationRules::strict()
    } else {
        ValidationRules::permissive()
    };
    let limits = MessageLimits::default();
    let messages: Vec<AgentMessage> = parts
        .iter()
        .filter_map(|text| AgentMessage::parse(text, &limits).ok())
        .collect();
    let surfaces = surface_ids(&parts);
    let mut first = node_processor(rules);
    let mut second = node_processor(rules);
    for message in &messages {
        let one = format!("{:?}", first.handle(message).map(|outcome| outcome.errors));
        let two = format!("{:?}", second.handle(message).map(|outcome| outcome.errors));
        assert_eq!(one, two, "one message is handled two ways");
        for surface in &surfaces {
            let tree = |processor: &MessageProcessor| match node_tree(processor, surface) {
                Ok(tree) => format!("{tree:?}"),
                Err(fault) => panic!("surface `{surface}`: {fault}"),
            };
            assert_eq!(tree(&first), tree(&second), "one surface resolves two ways");
        }
    }
});
