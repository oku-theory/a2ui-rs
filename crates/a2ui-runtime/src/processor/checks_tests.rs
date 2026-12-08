use super::*;
use crate::{CheckResult, NodeChange, Severity};

fn field(checks: Value) -> Value {
    json!({"id": "root", "component": "Field", "value": "x", "checks": checks})
}

fn rule(condition: Value, message: Option<&str>) -> Value {
    match message {
        Some(message) => json!({"condition": condition, "message": message}),
        None => json!({"condition": condition}),
    }
}

fn failed(code: Option<&str>, message: Option<&str>, severity: Severity) -> CheckResult {
    CheckResult {
        valid: false,
        code: code.map(str::to_owned),
        message: message.map(str::to_owned),
        severity,
    }
}

fn validation(processor: &MessageProcessor) -> Option<crate::Validation> {
    root_of(processor).validation.clone()
}

#[test]
fn a_node_without_checks_holds_no_validation() {
    let processor = built(json!([field(json!([]))]), json!({}));
    assert_that!(validation(&processor)).is_none();
}

#[test]
fn a_false_condition_fails_with_the_rules_message() {
    let processor = built(
        json!([field(json!([rule(
            json!({"@path": "/ok"}),
            Some("Accept")
        )]))]),
        json!({"ok": false}),
    );
    let held = validation(&processor).expect("validation");
    let expected = failed(None, Some("Accept"), Severity::Error);
    assert_that!(held.is_valid).is_false();
    assert_that!(held.errors).is_equal_to(vec!["Accept".to_owned()]);
    assert_that!(held.results).is_equal_to(vec![expected.clone()]);
    assert_that!(held.result).is_equal_to(Some(expected));
}

#[test]
fn a_true_condition_passes_silently() {
    let processor = built(
        json!([field(json!([rule(
            json!({"@path": "/ok"}),
            Some("Accept")
        )]))]),
        json!({"ok": true}),
    );
    let held = validation(&processor).expect("validation");
    assert_that!(held.is_valid).is_true();
    assert_that!(held.errors.is_empty()).is_true();
    assert_that!(held.results.is_empty()).is_true();
    assert_that!(held.result).is_none();
}

#[test]
fn a_result_object_keeps_its_code_and_severity_and_the_rule_message_wins() {
    let processor = built(
        json!([field(json!([
            rule(json!({"@path": "/a"}), Some("rule")),
            rule(json!({"@path": "/b"}), Some("rule b")),
            rule(json!({"@path": "/c"}), None),
        ]))]),
        json!({"a": {"valid": false, "code": "C", "message": "own", "severity": "warning"},
            "b": {"valid": false},
            "c": {"valid": false, "message": "own c"}}),
    );
    let held = validation(&processor).expect("validation");
    assert_that!(held.results).is_equal_to(vec![
        failed(Some("C"), Some("rule"), Severity::Warning),
        failed(None, Some("rule b"), Severity::Error),
        failed(None, Some("own c"), Severity::Error),
    ]);
    assert_that!(held.errors).is_equal_to(vec!["rule b".to_owned(), "own c".to_owned()]);
    assert_that!(held.is_valid).is_false();
}

#[test]
fn a_warning_and_an_info_do_not_block() {
    let processor = built(
        json!([field(json!([
            rule(json!({"@path": "/w"}), None),
            rule(json!({"@path": "/i"}), None),
        ]))]),
        json!({"w": {"valid": false, "severity": "warning"},
            "i": {"valid": false, "severity": "info"}}),
    );
    let held = validation(&processor).expect("validation");
    assert_that!(held.is_valid).is_true();
    assert_that!(held.errors.is_empty()).is_true();
    assert_that!(held.results.len()).is_equal_to(2);
    assert_that!(held.result.map(|result| result.severity)).is_equal_to(Some(Severity::Warning));
}

#[test]
fn a_write_recovers_the_node_and_reports_the_validation_update() {
    let mut processor = built(
        json!([field(json!([rule(
            json!({"@path": "/ok"}),
            Some("Accept")
        )]))]),
        json!({"ok": false}),
    );
    let root = processor.root("s").unwrap();
    let outcome = processor
        .handle(&message(json!({"version": V, "updateDataModel":
            {"surfaceId": "s", "path": "/ok", "value": true}})))
        .unwrap();
    assert_that!(validation(&processor).map(|held| held.is_valid)).is_equal_to(Some(true));
    assert_that!(outcome.changes.nodes).is_equal_to(vec![NodeChange::Updated {
        surface: "s".to_owned(),
        node: root,
        props: Vec::new(),
        metadata: false,
        accessibility: false,
        validation: true,
    }]);
}

#[test]
fn removing_the_checks_clears_the_validation() {
    let mut processor = built(
        json!([field(json!([rule(
            json!({"@path": "/ok"}),
            Some("Accept")
        )]))]),
        json!({"ok": false}),
    );
    processor
        .handle(&message(
            json!({"version": V, "updateComponents": {"surfaceId": "s",
            "components": [field(json!([]))]}}),
        ))
        .unwrap();
    assert_that!(validation(&processor)).is_none();
}

#[test]
fn a_failed_rule_without_any_message_is_invalid_with_no_error_text() {
    let processor = built(
        json!([field(json!([rule(json!({"@path": "/ok"}), None)]))]),
        json!({"ok": false}),
    );
    let held = validation(&processor).expect("validation");
    assert_that!(held.is_valid).is_false();
    assert_that!(held.errors.is_empty()).is_true();
    assert_that!(held.results).is_equal_to(vec![failed(None, None, Severity::Error)]);
}

#[rstest]
#[case::zero(json!(0), false)]
#[case::empty_string(json!(""), false)]
#[case::text_true(json!("TRUE"), true)]
#[case::nonzero(json!(2), true)]
#[case::null(json!(null), false)]
#[case::list(json!([true]), false)]
#[case::object_without_valid(json!({"message": "own"}), false)]
#[case::object_with_a_text_valid(json!({"valid": "true"}), false)]
fn a_condition_that_is_no_result_object_counts_as_the_boolean_it_coerces_to(
    #[case] given: Value,
    #[case] passes: bool,
) {
    let processor = built(
        json!([field(json!([rule(json!({"@path": "/v"}), Some("No"))]))]),
        json!({"v": given}),
    );
    let held = validation(&processor).expect("validation");
    assert_that!(held.is_valid).is_equal_to(passes);
    if !passes {
        assert_that!(held.results).is_equal_to(vec![failed(None, Some("No"), Severity::Error)]);
    }
}

#[test]
fn a_rule_without_a_condition_never_reaches_a_node() {
    let mut processor = processor(true);
    let error = processor
        .handle(&create(
            json!([field(json!([json!({"message": "orphan"})]))]),
            json!({}),
        ))
        .unwrap_err();
    assert_that!(error.to_string()).contains("condition");
    assert_that!(processor.surface("s").is_none()).is_true();
}

#[test]
fn a_condition_waiting_on_the_agent_adds_no_result_and_is_watched() {
    let processor = built(
        json!([field(json!([rule(ask(), Some("Wait"))]))]),
        json!({}),
    );
    let held = validation(&processor).expect("validation");
    assert_that!(held.is_valid).is_true();
    assert_that!(held.results.is_empty()).is_true();
    let tree = processor.trees.get("s").expect("a tree");
    assert_that!(tree.waiting_on(&ask_key())).is_equal_to(vec![root_of(&processor).id]);
}

#[test]
fn a_condition_the_evaluator_refuses_refuses_the_message() {
    let mut processor = processor(true);
    let error = processor
        .handle(&create(
            json!([field(json!([rule(fmt("Hi ${/unclosed"), None)]))]),
            json!({}),
        ))
        .unwrap_err();
    assert_that!(error.to_string()).contains("Unclosed interpolation");
    assert_that!(processor.surface("s").is_none()).is_true();
}

#[test]
fn a_templated_node_checks_in_its_item_scope() {
    let index = json!({"@call": "@index", "args": {}});
    let processor = built(
        json!([
            {"id": "root", "component": "Column",
             "children": {"path": "/rows", "componentId": "f"}},
            {"id": "f", "component": "Field", "value": "x", "checks": [
                rule(json!({"@path": "ok"}), Some("Row")),
                rule(index, Some("First")),
            ]},
        ]),
        json!({"rows": [{"ok": true}, {"ok": false}, {"ok": true}]}),
    );
    let Some(Prop::Nodes(ids)) = root_of(&processor).prop("children").cloned() else {
        panic!("no children");
    };
    let errors: Vec<Vec<String>> = ids
        .iter()
        .map(|id| {
            let node = processor.node("s", *id).expect("a row");
            node.validation.clone().expect("validation").errors
        })
        .collect();
    assert_that!(errors).is_equal_to(vec![
        vec!["First".to_owned()],
        vec!["Row".to_owned()],
        Vec::new(),
    ]);
}
