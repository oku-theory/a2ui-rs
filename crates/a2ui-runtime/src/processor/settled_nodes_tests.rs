use super::*;
use crate::processor::host_support::{answer, failure, sent};
use crate::{CheckResult, FixedClock, NodeChange, Severity, ValidationRules};

/// The id of the call the one message `outcome` sent asks for.
fn call_id(outcome: &Outcome) -> String {
    let messages = sent(outcome);
    assert_that!(messages.len()).is_equal_to(1);
    messages[0]["callAgentFunction"]["functionCallId"]
        .as_str()
        .expect("a call id")
        .to_owned()
}

fn text(processor: &MessageProcessor) -> Option<Prop> {
    root_of(processor).prop("text").cloned()
}

fn field() -> Value {
    json!({"id": "root", "component": "Field", "value": "x",
        "checks": [{"condition": ask(), "message": "Taken"}]})
}

#[test]
fn an_answer_refreshes_the_nodes_holding_the_call() {
    let mut processor = processor(true);
    let id = call_id(
        &processor
            .handle(&create(
                json!([{"id": "root", "component": "Text", "text": ask()}]),
                json!({}),
            ))
            .unwrap(),
    );
    let outcome = processor.handle(&answer(&id, json!("Hello"))).unwrap();
    assert_that!(text(&processor)).is_equal_to(Some(Prop::Binding {
        value: json!("Hello"),
        write: None,
    }));
    let root = root_of(&processor).id;
    assert_that!(outcome.changes.nodes).is_equal_to(vec![NodeChange::Updated {
        surface: "s".into(),
        node: root,
        props: vec!["text".into()],
        metadata: false,
        accessibility: false,
        validation: false,
    }]);
    assert_that!(outcome.outbound.is_empty()).is_true();
}

#[test]
fn a_failed_answer_keeps_the_binding_null_reports_once_and_asks_no_second_time() {
    let mut processor = processor(true);
    let id = call_id(
        &processor
            .handle(&create(
                json!([{"id": "root", "component": "Text", "text": ask()}]),
                json!({}),
            ))
            .unwrap(),
    );
    let outcome = processor
        .handle(&failure(&id, "EXECUTION_ERROR", "down"))
        .unwrap();
    assert_that!(outcome.errors.len()).is_equal_to(1);
    assert_that!(outcome.outbound.is_empty()).is_true();
    assert_that!(processor.calls.in_flight()).is_equal_to(0);
    assert_that!(text(&processor)).is_equal_to(Some(Prop::Binding {
        value: Value::Null,
        write: None,
    }));
}

#[test]
fn a_failed_answer_fails_the_check_that_waited_on_it() {
    let mut processor = processor(true);
    let id = call_id(
        &processor
            .handle(&create(json!([field()]), json!({})))
            .unwrap(),
    );
    let outcome = processor
        .handle(&failure(&id, "EXECUTION_ERROR", "down"))
        .unwrap();
    let held = root_of(&processor).validation.clone().expect("validation");
    let expected = CheckResult {
        valid: false,
        code: None,
        message: Some("Taken".into()),
        severity: Severity::Error,
    };
    assert_that!(held.is_valid).is_false();
    assert_that!(held.results).is_equal_to(vec![expected]);
    assert_that!(outcome.errors.len()).is_equal_to(1);
    assert_that!(outcome.outbound.is_empty()).is_true();
    let validation_changed = outcome.changes.nodes.iter().any(|change| {
        matches!(
            change,
            NodeChange::Updated {
                accessibility: false,
                validation: true,
                ..
            }
        )
    });
    assert_that!(validation_changed).is_true();
}

#[test]
fn the_answer_to_an_imperative_call_changes_no_node() {
    let mut processor = built(
        json!([{"id": "root", "component": "Text", "text": "hi"}]),
        json!({}),
    );
    let call = json!({"@call": "ask", "catalogId": "t", "args": {}});
    let call = call.as_object().cloned().unwrap_or_default();
    processor.call_agent("s", "c1", &call, None).unwrap();
    let outcome = processor.handle(&answer("c1", json!(1))).unwrap();
    assert_that!(outcome.changes.nodes.is_empty()).is_true();
}

fn same(value: Value) -> Value {
    json!({"@call": "same", "args": {"value": value}})
}

/// A processor on a clock the test moves, with a default timeout of 40 ms.
fn timed(components: Value) -> (MessageProcessor, std::sync::Arc<FixedClock>) {
    let catalogs = catalogs();
    let functions = functions(&catalogs);
    let clock = std::sync::Arc::new(FixedClock::default());
    let mut processor = MessageProcessor::new(catalogs, clock.clone())
        .with_functions(functions)
        .with_rules(ValidationRules::permissive())
        .with_nodes(true)
        .with_default_timeout_ms(40);
    processor.handle(&create(components, json!({}))).unwrap();
    (processor, clock)
}

fn null_text() -> Option<Prop> {
    Some(Prop::Binding {
        value: Value::Null,
        write: None,
    })
}

#[test]
fn a_timeout_refreshes_no_node_and_sends_no_call() {
    let (mut processor, clock) = timed(json!([{"id": "root", "component": "Text", "text": ask()}]));
    clock.advance(40);

    let outcome = processor.expire();

    assert_that!(outcome.outbound.is_empty()).is_true();
    assert_that!(outcome.errors.is_empty()).is_true();
    assert_that!(outcome.changes.nodes.is_empty()).is_true();
    assert_that!(processor.calls.in_flight()).is_equal_to(0);
    assert_that!(text(&processor)).is_equal_to(null_text());
}

#[test]
fn a_disposal_refreshes_no_node_and_sends_no_call() {
    let (mut processor, _) = timed(json!([{"id": "root", "component": "Text", "text": ask()}]));

    let outcome = processor.dispose();

    assert_that!(outcome.outbound.is_empty()).is_true();
    assert_that!(outcome.changes.nodes.is_empty()).is_true();
    assert_that!(text(&processor)).is_equal_to(null_text());
}

#[test]
fn an_answer_refreshes_every_node_sharing_the_call_key() {
    let mut processor = processor(true);
    let outcome = processor
        .handle(&create(
            json!([{"id": "root", "component": "Column", "children": ["a", "b"]},
                   {"id": "a", "component": "Text", "text": ask()},
                   {"id": "b", "component": "Text", "text": ask()}]),
            json!({}),
        ))
        .unwrap();
    let id = call_id(&outcome);

    let outcome = processor.handle(&answer(&id, json!("Hi"))).unwrap();

    let updated = outcome
        .changes
        .nodes
        .iter()
        .filter(|change| matches!(change, NodeChange::Updated { .. }))
        .count();
    assert_that!(updated).is_equal_to(2);
    let root = root_of(&processor);
    let Some(Prop::Nodes(ids)) = root.prop("children").cloned() else {
        panic!("children expected");
    };
    for node in ids {
        let node = processor.node("s", node).expect("a child");
        assert_that!(node.prop("text").cloned()).is_equal_to(Some(Prop::Binding {
            value: json!("Hi"),
            write: None,
        }));
    }
}

#[test]
fn a_write_after_a_failed_answer_sends_the_failed_call_again() {
    let mut processor = processor(true);
    let id = call_id(
        &processor
            .handle(&create(
                json!([{"id": "root", "component": "Text",
                        "text": same(json!([ask(), {"@path": "/n"}]))}]),
                json!({"n": 1}),
            ))
            .unwrap(),
    );
    processor
        .handle(&failure(&id, "EXECUTION_ERROR", "down"))
        .unwrap();

    let outcome = processor
        .handle(&message(json!({"version": V, "updateDataModel":
            {"surfaceId": "s", "path": "/n", "value": 2}})))
        .unwrap();

    assert_that!(sent(&outcome).len()).is_equal_to(1);
}

#[rstest]
#[case::string("Text", "text", json!(""))]
#[case::boolean("Check", "value", json!(false))]
fn an_error_that_is_no_failed_call_keeps_the_coercion(
    #[case] component: &str,
    #[case] prop: &str,
    #[case] expected: Value,
) {
    let mut processor = processor(true);
    let outcome = processor
        .handle(&create(
            json!([{"id": "root", "component": component, prop: {"@call": "boom"}}]),
            json!({}),
        ))
        .unwrap();
    assert_that!(outcome.errors.len()).is_equal_to(1);
    assert_that!(root_of(&processor).prop(prop).cloned()).is_equal_to(Some(Prop::Binding {
        value: expected,
        write: None,
    }));
}

#[test]
fn a_refresh_the_tree_refuses_after_the_answer_reports_and_keeps_the_nodes() {
    let mut processor = processor(true);
    let id = call_id(
        &processor
            .handle(&create(
                json!([{"id": "root", "component": "Text",
                        "text": {"@call": "fmt", "args": {"value": ask()}}}]),
                json!({}),
            ))
            .unwrap(),
    );

    let outcome = processor
        .handle(&answer(&id, json!("Hi ${/unclosed")))
        .unwrap();

    assert_that!(outcome.errors.len()).is_equal_to(1);
    assert_that!(outcome.errors[0].surface_id()).is_equal_to(Some("s"));
    assert_that!(outcome.settled.len()).is_equal_to(1);
    assert_that!(text(&processor)).is_equal_to(null_text());
}
