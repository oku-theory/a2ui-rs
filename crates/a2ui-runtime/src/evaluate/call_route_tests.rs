use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;
use crate::evaluate::test_support::{Recorder, evaluate_routed, only_error};
use crate::evaluate::{Evaluation, MAX_EVALUATION_STEPS, Scope};
use crate::{DataModel, ErrorCode, Pointer};

/// `value` evaluated at the root of surface `s1`, whose default catalog is `default`.
fn at_root(value: Value, default: Option<&str>, router: &mut Recorder) -> Evaluation {
    let data = DataModel::default();
    evaluate_routed(&value, &Scope::new("s1", default, &data), router)
}

fn args(value: Value) -> crate::Args {
    match value {
        Value::Object(map) => map,
        other => panic!("not an object: {other}"),
    }
}

#[test]
fn undeclared_function_routes_with_resolved_catalog_id() {
    let mut router = Recorder::new(|_| Routed::Value(json!(5)));

    let evaluation = at_root(
        json!({"@call": "remote", "args": {"a": 1}}),
        Some("c"),
        &mut router,
    );

    assert_that!(evaluation.value).is_equal_to(json!(5));
    assert_that!(evaluation.errors).is_empty();
    assert_that!(evaluation.pending).is_false();
    let (request, mode) = &router.asked[0];
    assert_that!(request.catalog_id.as_str()).is_equal_to("c");
    assert_that!(request.name.as_str()).is_equal_to("remote");
    assert_that!(request.args.clone()).is_equal_to(args(json!({"a": 1})));
    assert_that!(*mode).is_equal_to(Mode::Reactive);
}

#[test]
fn own_catalog_is_the_one_sent() {
    let mut router = Recorder::pending();

    at_root(
        json!({"@call": "remote", "catalogId": "d"}),
        Some("c"),
        &mut router,
    );

    assert_that!(router.asked[0].0.catalog_id.as_str()).is_equal_to("d");
}

#[test]
fn declared_schema_only_function_routes() {
    let mut router = Recorder::new(|_| Routed::Value(json!("far")));

    let evaluation = at_root(json!({"@call": "ghost"}), Some("c"), &mut router);

    assert_that!(evaluation.value).is_equal_to(json!("far"));
    assert_that!(router.asked).has_length(1);
}

#[test]
fn implemented_function_runs_locally() {
    let mut router = Recorder::pending();

    let evaluation = at_root(json!({"@call": "site"}), Some("c"), &mut router);

    assert_that!(evaluation.value).is_equal_to(json!("c"));
    assert_that!(router.asked).is_empty();
}

#[test]
fn agent_value_feeds_local_function() {
    let mut router = Recorder::new(|_| Routed::Value(json!("x")));

    let evaluation = at_root(
        json!({"@call": "echo", "args": {"value": {"@call": "remote"}}}),
        Some("c"),
        &mut router,
    );

    assert_that!(evaluation.value).is_equal_to(json!({"catalog": "c", "value": "x"}));
    assert_that!(evaluation.errors).is_empty();
}

#[test]
fn pending_argument_makes_call_pending_and_does_not_run_it() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"@call": "echo", "args": {"value": {"@call": "remote"}}}),
        Some("c"),
        &mut router,
    );

    assert_that!(evaluation.pending).is_true();
    assert_that!(evaluation.value).is_equal_to(Value::Null);
    assert_that!(evaluation.errors).is_empty();
}

#[test]
fn pending_argument_makes_routed_call_pending_without_sending_it() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"@call": "outer", "args": {"v": {"@call": "inner"}}}),
        Some("c"),
        &mut router,
    );

    assert_that!(evaluation.pending).is_true();
    assert_that!(router.asked).has_length(1);
    assert_that!(router.asked[0].0.name.as_str()).is_equal_to("inner");
}

#[test]
fn failed_argument_stops_enclosing_call_with_one_error() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"@call": "remote", "args": {"v": {"@call": "secret"}}}),
        Some("c"),
        &mut router,
    );

    assert_that!(evaluation.value).is_equal_to(Value::Null);
    assert_that!(evaluation.pending).is_false();
    assert_that!(router.asked).is_empty();
    assert_that!(only_error(evaluation).to_string())
        .is_equal_to("Function 'secret' cannot be called by renderer".to_owned());
}

#[test]
fn local_function_with_failed_argument_does_not_run() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"@call": "echo", "args": {"value": {"@call": "secret"}}}),
        Some("c"),
        &mut router,
    );

    assert_that!(evaluation.value).is_equal_to(Value::Null);
    assert_that!(evaluation.errors).has_length(1);
}

#[test]
fn agent_only_function_is_refused_and_not_sent() {
    let mut router = Recorder::pending();

    let evaluation = at_root(json!({"@call": "secret"}), Some("c"), &mut router);

    assert_that!(router.asked).is_empty();
    assert_that!(only_error(evaluation).to_string())
        .is_equal_to("Function 'secret' cannot be called by renderer".to_owned());
}

#[test]
fn activation_required_without_it_is_not_sent() {
    let mut router = Recorder::pending();

    let evaluation = at_root(json!({"@call": "open"}), Some("c"), &mut router);

    assert_that!(router.asked).is_empty();
    assert_that!(only_error(evaluation).to_string())
        .is_equal_to("Function 'open' requires user activation".to_owned());
}

#[test]
fn invalid_schema_args_are_not_sent_one_error() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"@call": "lookup", "args": {"q": 1}}),
        Some("c"),
        &mut router,
    );

    assert_that!(router.asked).is_empty();
    let error = only_error(evaluation);
    assert_that!(error.code()).is_equal_to(ErrorCode::ExpressionError);
    assert_that!(error.to_string()).starts_with("Validation failed for function 'lookup': ");
}

#[test]
fn declared_function_args_are_sent_with_defaults() {
    let mut router = Recorder::pending();

    at_root(
        json!({"@call": "lookup", "args": {"q": "x"}}),
        Some("c"),
        &mut router,
    );

    assert_that!(router.asked[0].0.args.clone()).is_equal_to(args(json!({"q": "x", "n": 5})));
}

#[test]
fn undeclared_function_args_are_sent_as_they_are() {
    let mut router = Recorder::pending();

    at_root(
        json!({"@call": "remote", "args": {"n": "x"}}),
        Some("c"),
        &mut router,
    );

    assert_that!(router.asked[0].0.args.clone()).is_equal_to(args(json!({"n": "x"})));
}

#[test]
fn index_is_never_routed() {
    let mut router = Recorder::pending();

    let evaluation = at_root(json!({"@call": "@index"}), Some("c"), &mut router);

    assert_that!(router.asked).is_empty();
    assert_that!(evaluation.errors).has_length(1);
}

#[test]
fn unknown_catalog_is_not_routed() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"@call": "remote", "catalogId": "missing"}),
        Some("c"),
        &mut router,
    );

    assert_that!(router.asked).is_empty();
    assert_that!(only_error(evaluation).to_string()).contains("missing");
}

#[test]
fn no_default_catalog_is_not_routed() {
    let mut router = Recorder::pending();

    let evaluation = at_root(json!({"@call": "remote"}), None, &mut router);

    assert_that!(router.asked).is_empty();
    assert_that!(evaluation.errors).has_length(1);
}

#[test]
fn template_part_never_routes() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"@call": "fmt", "args": {"value": "a ${remote()} b"}}),
        Some("c"),
        &mut router,
    );

    assert_that!(router.asked).is_empty();
    assert_that!(evaluation.pending).is_false();
    assert_that!(only_error(evaluation).to_string()).is_equal_to(
        "Function 'remote' has no renderer implementation and no agent route".to_owned(),
    );
}

#[test]
fn sibling_agent_arguments_are_sent_together() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"a": {"@call": "first"}, "b": [{"@call": "second"}]}),
        Some("c"),
        &mut router,
    );

    let names: Vec<_> = router.asked.iter().map(|(r, _)| r.name.clone()).collect();
    assert_that!(names).is_equal_to(vec!["first".to_owned(), "second".to_owned()]);
    assert_that!(evaluation.pending).is_true();
}

/// An `outer` call over an `inner` one, answered by `inner_answer`; `outer` is a value.
fn outer_over_inner(inner_answer: Routed) -> (Evaluation, Recorder) {
    let mut inner_answer = Some(inner_answer);
    let mut router = Recorder::new(move |request| {
        if request.name == "inner" {
            inner_answer.take().unwrap_or(Routed::Pending)
        } else {
            Routed::Value(json!("sent"))
        }
    });
    let evaluation = at_root(
        json!({"@call": "outer", "args": {"v": {"@call": "inner"}}}),
        Some("c"),
        &mut router,
    );
    (evaluation, router)
}

#[test]
fn router_failure_is_one_error() {
    let mut router = Recorder::new(|_| Routed::Failed {
        error: crate::evaluate::not_routed("remote"),
        reported: false,
    });

    let evaluation = at_root(json!({"@call": "remote"}), Some("c"), &mut router);

    assert_that!(evaluation.value).is_equal_to(Value::Null);
    assert_that!(only_error(evaluation).to_string()).is_equal_to(
        "Function 'remote' has no renderer implementation and no agent route".to_owned(),
    );
}

#[test]
fn reported_router_failure_is_null_without_an_error() {
    let mut router = Recorder::new(|_| Routed::Failed {
        error: crate::evaluate::not_routed("remote"),
        reported: true,
    });

    let evaluation = at_root(json!({"@call": "remote"}), Some("c"), &mut router);

    assert_that!(evaluation.errors).is_empty();
    assert_that!(evaluation.value).is_equal_to(Value::Null);
    assert_that!(evaluation.pending).is_false();
}

#[test]
fn reported_failed_argument_stops_the_enclosing_call_silently() {
    let (evaluation, router) = outer_over_inner(Routed::Failed {
        error: crate::evaluate::not_routed("inner"),
        reported: true,
    });

    assert_that!(evaluation.errors).is_empty();
    assert_that!(evaluation.value).is_equal_to(Value::Null);
    assert_that!(evaluation.pending).is_false();
    assert_that!(router.asked).has_length(1);
}

#[test]
fn unreported_failed_argument_stops_the_enclosing_call_with_one_error() {
    let (evaluation, router) = outer_over_inner(Routed::Failed {
        error: crate::evaluate::not_routed("inner"),
        reported: false,
    });

    assert_that!(router.asked).has_length(1);
    assert_that!(only_error(evaluation).to_string()).is_equal_to(
        "Function 'inner' has no renderer implementation and no agent route".to_owned(),
    );
}

#[test]
fn failed_and_pending_arguments_together_stop_the_call_and_stay_pending() {
    let mut router = Recorder::new(|request| match request.name.as_str() {
        "a" => Routed::Pending,
        _ => Routed::Failed {
            error: crate::evaluate::not_routed("b"),
            reported: true,
        },
    });

    let evaluation = at_root(
        json!({"@call": "outer", "args": {"x": {"@call": "a"}, "y": {"@call": "b"}}}),
        Some("c"),
        &mut router,
    );

    assert_that!(evaluation.pending).is_true();
    assert_that!(evaluation.errors).is_empty();
    assert_that!(router.asked).has_length(2);
}

#[test]
fn pending_argument_of_a_declared_function_is_not_validated() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"@call": "lookup", "args": {"q": {"@call": "inner"}}}),
        Some("c"),
        &mut router,
    );

    assert_that!(evaluation.errors).is_empty();
    assert_that!(evaluation.pending).is_true();
    assert_that!(router.asked).has_length(1);
}

#[test]
fn call_after_the_budget_is_spent_in_its_arguments_is_not_sent() {
    let mut router = Recorder::new(|_| Routed::Value(json!(1)));
    let nested = vec![json!({"@call": "inner"}); MAX_EVALUATION_STEPS + 10];

    at_root(
        json!({"@call": "outer", "args": {"v": nested}}),
        Some("c"),
        &mut router,
    );

    assert_that!(router.asked.iter().any(|(r, _)| r.name == "outer")).is_false();
    assert_that!(router.asked.len()).is_equal_to(MAX_EVALUATION_STEPS - 1);
}

#[test]
fn imperative_scope_routes_in_imperative_mode() {
    let mut router = Recorder::pending();
    let data = DataModel::default();

    evaluate_routed(
        &json!({"@call": "remote"}),
        &Scope::new("s1", Some("c"), &data).imperative(),
        &mut router,
    );

    assert_that!(router.asked[0].1).is_equal_to(Mode::Imperative);
}

#[test]
fn set_data_in_binding_is_an_expression_error() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"@call": "store", "args": {"path": "/a", "value": 1}}),
        Some("c"),
        &mut router,
    );

    assert_that!(evaluation.writes).is_empty();
    assert_that!(only_error(evaluation).to_string())
        .is_equal_to("A data model write is only allowed from an action".to_owned());
}

#[test]
fn set_data_in_imperative_scope_is_recorded_in_order() {
    let mut router = Recorder::pending();
    let data = DataModel::new(json!({"items": [0, 1]}));
    let base = Pointer::parse("/items/1").unwrap();
    let scope = Scope::new("s1", Some("c"), &data)
        .in_template(base, 1)
        .imperative();
    let steps = json!([
        {"@call": "store", "args": {"path": "/a", "value": 1}},
        {"@call": "store", "args": {"path": "name", "value": "x"}},
    ]);

    let evaluation = evaluate_routed(&steps, &scope, &mut router);

    assert_that!(evaluation.errors).is_empty();
    assert_that!(evaluation.writes).is_equal_to(vec![
        (Pointer::parse("/a").unwrap(), json!(1)),
        (Pointer::parse("/items/1/name").unwrap(), json!("x")),
    ]);
}

#[test]
fn routed_calls_are_bounded_by_the_step_budget() {
    let mut router = Recorder::new(|_| Routed::Value(json!(1)));
    let calls = vec![json!({"@call": "remote"}); MAX_EVALUATION_STEPS + 10];

    let evaluation = at_root(Value::Array(calls), Some("c"), &mut router);

    assert_that!(router.asked.len()).is_equal_to(MAX_EVALUATION_STEPS);
    let last = evaluation.errors.last().map(crate::Error::code);
    assert_that!(last).is_equal_to(Some(ErrorCode::RecursionLimitExceeded));
}

#[test]
fn unknown_system_function_is_refused_and_not_sent() {
    let mut router = Recorder::pending();

    let evaluation = at_root(
        json!({"@call": "@unknownSystemFunction"}),
        Some("c"),
        &mut router,
    );

    assert_that!(router.asked).is_empty();
    assert_that!(only_error(evaluation).to_string()).contains("'@unknownSystemFunction'");
}
