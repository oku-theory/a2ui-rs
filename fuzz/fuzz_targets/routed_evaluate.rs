//! Fuzzes `Evaluator::evaluate_routed` with arbitrary JSON and a router that reads its answers.
//!
//! Input: a JSON value, a NUL, then script bytes (any bytes). The first script byte's low bit
//! also picks an imperative scope. Each byte answers one routed call: pending, a value, a
//! failure, a failure already reported. The basic catalog has no implementation bound, so every
//! call it declares routes, as does every call it does not. The oracles: the router is asked at
//! most `MAX_EVALUATION_STEPS` times, and one input evaluates the same twice. A panic or a hang
//! is the finding.

#![no_main]

use a2ui_fuzz::basic;
use a2ui_runtime::{
    AgentRequest, Catalog, CatalogSet, DataModel, Evaluator, FunctionRegistry,
    MAX_EVALUATION_STEPS, Mode, Routed, Router, Scope,
};
use libfuzzer_sys::fuzz_target;
use serde_json::Value;

/// A router answering each call from the next script byte, then pending.
struct Scripted<'a> {
    script: std::slice::Iter<'a, u8>,
    asked: usize,
}

impl Router for Scripted<'_> {
    fn agent_call(&mut self, request: AgentRequest, _: Mode) -> Routed {
        self.asked += 1;
        match self.script.next().map(|byte| byte % 4) {
            Some(1) => Routed::Value(Value::from(request.name)),
            Some(2 | 3) => failed(self.script.len().is_multiple_of(2)),
            _ => Routed::Pending,
        }
    }
}

/// A failed route, `reported` or not; its error is any one the runtime raises.
fn failed(reported: bool) -> Routed {
    match Catalog::parse("{", None, None) {
        Err(error) => Routed::Failed { error, reported },
        Ok(_) => Routed::Pending,
    }
}

fuzz_target!(|data: &[u8]| {
    let mut parts = data.splitn(2, |&byte| byte == 0);
    let (Some(text), Some(script)) = (parts.next(), parts.next()) else {
        return;
    };
    let Ok(Ok(value)) = std::str::from_utf8(text).map(serde_json::from_str::<Value>) else {
        return;
    };
    let mut catalogs = CatalogSet::new();
    // A catalog is not `Clone`: the basic one reloads from its own JSON.
    let Ok(owned) = Catalog::parse(&basic().to_json().to_string(), None, None) else {
        panic!("the basic catalog does not reload from its own JSON");
    };
    if catalogs.insert(owned).is_err() {
        return;
    }
    let functions = FunctionRegistry::new();
    let evaluator = Evaluator::new(&catalogs, &functions);
    let model = DataModel::default();
    let imperative = script.first().is_some_and(|byte| byte % 2 == 1);
    let run = || {
        let mut scope = Scope::new("s", Some(basic().id()), &model);
        if imperative {
            scope = scope.imperative();
        }
        let mut router = Scripted {
            script: script.iter(),
            asked: 0,
        };
        let evaluation = evaluator.evaluate_routed(&value, &scope, &mut router);
        assert!(
            router.asked <= MAX_EVALUATION_STEPS,
            "the router was asked past the budget"
        );
        (
            evaluation.value,
            evaluation
                .errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            evaluation.pending,
            evaluation.writes,
        )
    };
    assert_eq!(run(), run(), "one input evaluates two ways");
});
