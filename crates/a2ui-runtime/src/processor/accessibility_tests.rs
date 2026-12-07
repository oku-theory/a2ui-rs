use super::*;
use crate::{Accessibility, Live, NodeChange};

fn with(accessibility: Option<Value>) -> Value {
    let mut component = json!({"id": "root", "component": "Text", "text": "a"});
    if let Some(accessibility) = accessibility {
        component["accessibility"] = accessibility;
    }
    component
}

fn replace(component: Value) -> AgentMessage {
    update(json!([component]))
}

fn named(outcome: &Outcome) -> Vec<Vec<String>> {
    outcome
        .changes
        .nodes
        .iter()
        .filter_map(|change| match change {
            NodeChange::Updated { props, .. } => Some(props.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn node_accessibility_literals_are_carried() {
    let processor = built(
        json!([with(Some(json!({
            "label": "Save", "description": "Saves the form", "live": "assertive", "hidden": true
        })))]),
        json!({}),
    );
    let expected = Accessibility {
        label: Some("Save".into()),
        description: Some("Saves the form".into()),
        live: Live::Assertive,
        hidden: Some(true),
    };
    assert_that!(root_of(&processor).accessibility.clone()).is_equal_to(Some(expected));
    assert_that!(root_of(&processor).prop("accessibility")).is_none();
}

#[test]
fn node_accessibility_absent_key_is_none() {
    let processor = built(json!([with(None)]), json!({}));
    assert_that!(root_of(&processor).accessibility.clone()).is_none();
}

#[test]
fn node_accessibility_without_live_is_off() {
    let processor = built(json!([with(Some(json!({"label": "x"})))]), json!({}));
    let accessibility = root_of(&processor).accessibility.clone().unwrap();
    assert_that!(accessibility.live).is_equal_to(Live::Off);
}

#[test]
fn handle_accessibility_change_names_accessibility_once() {
    let mut processor = built(json!([with(Some(json!({"label": "a"})))]), json!({}));
    let outcome = processor
        .handle(&replace(with(Some(json!({"label": "b"})))))
        .unwrap();
    assert_that!(named(&outcome)).is_equal_to(vec![vec!["accessibility".to_owned()]]);
    let label = root_of(&processor).accessibility.clone().unwrap().label;
    assert_that!(label).is_equal_to(Some("b".to_owned()));
}

#[test]
fn handle_update_omitting_accessibility_clears_it() {
    let mut processor = built(json!([with(Some(json!({"label": "a"})))]), json!({}));
    let outcome = processor.handle(&replace(with(None))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(vec![vec!["accessibility".to_owned()]]);
    assert_that!(root_of(&processor).accessibility.clone()).is_none();
}

#[test]
fn handle_same_accessibility_emits_nothing() {
    let accessibility = json!({"label": "a", "live": "polite"});
    let mut processor = built(json!([with(Some(accessibility.clone()))]), json!({}));
    let outcome = processor
        .handle(&replace(with(Some(accessibility))))
        .unwrap();
    assert_that!(outcome.changes.nodes.is_empty()).is_true();
}

#[test]
fn handle_unknown_accessibility_key_is_refused_and_changes_nothing() {
    let mut processor = built(json!([with(Some(json!({"label": "a"})))]), json!({}));
    let result = processor.handle(&replace(with(Some(json!({"role": "button"})))));
    assert_that!(result.unwrap_err().path()).is_equal_to(Some("/components/0/accessibility/role"));
    let label = root_of(&processor).accessibility.clone().unwrap().label;
    assert_that!(label).is_equal_to(Some("a".to_owned()));
}

#[test]
fn handle_unknown_type_node_carries_accessibility() {
    let widget = |label: &str| json!({"id": "root", "component": "Widget", "accessibility": {"label": label}});
    let mut processor = processor(true);
    processor
        .handle(&create(json!([widget("a")]), json!({})))
        .unwrap();
    let outcome = processor.handle(&replace(widget("b"))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(vec![vec!["accessibility".to_owned()]]);
}

#[test]
fn handle_unknown_type_with_a_bad_accessibility_key_is_refused_at_the_field() {
    let mut processor = processor(true);
    let widget = json!({"id": "root", "component": "Widget", "accessibility": {"role": "x"}});
    let result = processor.handle(&create(json!([widget]), json!({})));
    assert_that!(result.unwrap_err().path()).is_equal_to(Some("/components/0/accessibility/role"));
}
