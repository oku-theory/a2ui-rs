use serde_json::{Value, json};
use speculoos::prelude::*;

use super::{Called, Request};
use crate::evaluate::test_support::{Recorder, bind, catalog, catalogs};
use crate::evaluate::{Evaluator, MAX_EVALUATION_STEPS, Routed, Scope};
use crate::{DataModel, Error, FunctionRegistry};

/// Runs function `name` of catalog `c` with `args` against a registry binding `lookup` too.
fn run(name: &str, args: &Value, router: &mut Recorder) -> Called {
    let catalogs = catalogs();
    let catalog = catalog("c");
    let mut functions = FunctionRegistry::new();
    bind(&mut functions, &catalog);
    functions
        .register(&catalog, "lookup", |args, _| Ok(json!({"got": args})))
        .unwrap();
    functions
        .register(&catalog, "ghost", |_, _| {
            Err(Error::function("ghost", "no"))
        })
        .unwrap();
    let declared = catalogs.get("c").and_then(|c| c.function(name)).unwrap();
    let implementation = functions.implementation("c", name).unwrap();
    let request = Request {
        catalog: catalogs.get("c").unwrap(),
        function: declared,
        implementation,
        args: args.as_object(),
    };
    let data = DataModel::default();
    Evaluator::new(&catalogs, &functions).call_function(
        &request,
        &Scope::new("s1", Some("c"), &data),
        router,
    )
}

#[test]
fn call_function_runs_the_implementation_on_resolved_arguments() {
    let mut router = Recorder::pending();

    let called = run("lookup", &json!({"q": "x"}), &mut router);

    assert!(matches!(&called, Called::Done(v) if *v == json!({"got": {"q": "x", "n": 5}})));
    assert_that!(router.asked).is_empty();
}

#[test]
fn call_function_with_a_pending_argument_waits() {
    let mut router = Recorder::pending();

    let called = run("lookup", &json!({"q": {"@call": "remote"}}), &mut router);

    assert!(matches!(called, Called::Pending));
    assert_that!(router.asked).has_length(1);
}

#[test]
fn call_function_with_an_answered_argument_uses_its_value() {
    let mut router = Recorder::new(|_| Routed::Value(json!("y")));

    let called = run("lookup", &json!({"q": {"@call": "remote"}}), &mut router);

    assert!(matches!(&called, Called::Done(v) if v["got"]["q"] == json!("y")));
}

#[test]
fn call_function_with_arguments_breaking_the_schema_is_invalid() {
    let mut router = Recorder::pending();

    let called = run("lookup", &json!({"q": 3}), &mut router);

    assert!(matches!(called, Called::Invalid(_)));
}

#[test]
fn call_function_with_a_failing_argument_is_args_error() {
    let mut router = Recorder::pending();

    let called = run(
        "lookup",
        &json!({"q": {"@path": "/__proto__"}}),
        &mut router,
    );

    assert!(matches!(called, Called::Args(_)));
}

#[test]
fn call_function_with_an_argument_failed_and_reported_is_failed() {
    let mut router = Recorder::new(|_| Routed::Failed {
        error: Error::function("remote", "down"),
        reported: true,
    });

    let called = run("lookup", &json!({"q": {"@call": "remote"}}), &mut router);

    assert!(matches!(called, Called::Failed));
}

#[test]
fn call_function_with_an_argument_failed_unreported_is_args_error() {
    let mut router = Recorder::new(|_| Routed::Failed {
        error: Error::function("remote", "down"),
        reported: false,
    });

    let called = run("lookup", &json!({"q": {"@call": "remote"}}), &mut router);

    assert!(matches!(called, Called::Args(_)));
}

#[test]
fn call_function_whose_implementation_fails_is_failed() {
    let mut router = Recorder::pending();

    let called = run("ghost", &json!({}), &mut router);

    assert!(matches!(called, Called::Failed));
}

#[test]
fn call_function_past_the_budget_is_an_args_error_and_runs_nothing() {
    let mut router = Recorder::new(|_| Routed::Value(json!(1)));
    let nested = vec![json!({"@call": "inner"}); MAX_EVALUATION_STEPS + 10];

    let called = run("lookup", &json!({"q": "x", "v": nested}), &mut router);

    assert!(matches!(called, Called::Args(_)));
}

#[test]
fn call_function_without_arguments_runs_with_none() {
    let mut router = Recorder::pending();

    let called = run("ghost", &Value::Null, &mut router);

    assert!(matches!(called, Called::Failed));
}
