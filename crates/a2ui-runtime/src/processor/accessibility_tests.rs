use rstest::rstest;

use super::*;
use crate::processor::host_support::{answer, sent};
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

/// The `(props, accessibility)` of each `Updated` change.
fn named(outcome: &Outcome) -> Vec<(Vec<String>, bool)> {
    outcome
        .changes
        .nodes
        .iter()
        .filter_map(|change| match change {
            NodeChange::Updated {
                props,
                accessibility,
                ..
            } => Some((props.clone(), *accessibility)),
            _ => None,
        })
        .collect()
}

/// What `named` reports for a change that touched nothing but the accessibility attributes.
fn accessibility_only() -> Vec<(Vec<String>, bool)> {
    vec![(Vec::new(), true)]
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
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
    let label = root_of(&processor).accessibility.clone().unwrap().label;
    assert_that!(label).is_equal_to(Some("b".to_owned()));
}

#[test]
fn handle_update_omitting_accessibility_clears_it() {
    let mut processor = built(json!([with(Some(json!({"label": "a"})))]), json!({}));
    let outcome = processor.handle(&replace(with(None))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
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
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
}

#[test]
fn handle_unknown_type_with_a_bad_accessibility_key_is_refused_at_the_field() {
    let mut processor = processor(true);
    let widget = json!({"id": "root", "component": "Widget", "accessibility": {"role": "x"}});
    let result = processor.handle(&create(json!([widget]), json!({})));
    assert_that!(result.unwrap_err().path()).is_equal_to(Some("/components/0/accessibility/role"));
}

fn bound(key: &str, binding: Value) -> Value {
    with(Some(json!({ key: binding })))
}

fn label_of(processor: &MessageProcessor) -> Option<String> {
    root_of(processor).accessibility.clone().unwrap().label
}

fn description_of(processor: &MessageProcessor) -> Option<String> {
    root_of(processor)
        .accessibility
        .clone()
        .unwrap()
        .description
}

#[rstest]
#[case::label("label", label_of)]
#[case::description("description", description_of)]
fn handle_write_to_a_bound_text_updates_the_node(
    #[case] key: &str,
    #[case] read: fn(&MessageProcessor) -> Option<String>,
) {
    let mut processor = built(
        json!([bound(key, json!({"@path": "/l"}))]),
        json!({"l": "a"}),
    );
    assert_that!(read(&processor)).is_equal_to(Some("a".to_owned()));
    let outcome = processor.handle(&set("/l", json!("b"))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
    assert_that!(read(&processor)).is_equal_to(Some("b".to_owned()));
}

#[test]
fn handle_write_to_a_bound_hidden_updates_the_node() {
    let mut processor = built(
        json!([bound("hidden", json!({"@path": "/h"}))]),
        json!({"h": false}),
    );
    let hidden = |p: &MessageProcessor| root_of(p).accessibility.clone().unwrap().hidden;
    assert_that!(hidden(&processor)).is_equal_to(Some(false));
    let outcome = processor.handle(&set("/h", json!(true))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
    assert_that!(hidden(&processor)).is_equal_to(Some(true));
}

#[test]
fn handle_write_to_an_unrelated_path_leaves_accessibility_alone() {
    let mut processor = built(
        json!([bound("label", json!({"@path": "/l"}))]),
        json!({"l": "a", "other": 1}),
    );
    let outcome = processor.handle(&set("/other", json!(2))).unwrap();
    assert_that!(outcome.changes.nodes.is_empty()).is_true();
}

#[test]
fn node_accessibility_call_resolves_to_its_value() {
    let call = json!({"@call": "same", "args": {"value": "Save"}});
    let processor = built(json!([bound("label", call)]), json!({}));
    assert_that!(label_of(&processor)).is_equal_to(Some("Save".to_owned()));
}

#[test]
fn node_accessibility_call_waiting_for_the_agent_reads_as_absent_then_answers() {
    let mut processor = processor(true);
    let sent_call = processor
        .handle(&create(json!([bound("label", ask())]), json!({})))
        .unwrap();
    let id = sent(&sent_call)[0]["callAgentFunction"]["functionCallId"]
        .as_str()
        .expect("a call id")
        .to_owned();
    assert_that!(label_of(&processor)).is_none();
    let outcome = processor.handle(&answer(&id, json!("Answer"))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
    assert_that!(label_of(&processor)).is_equal_to(Some("Answer".to_owned()));
}

#[test]
fn node_accessibility_relative_path_resolves_in_the_item_scope() {
    let components = json!([
        {"id": "root", "component": "Column",
         "children": {"path": "/items", "componentId": "row"}},
        {"id": "row", "component": "Text", "text": "t",
         "accessibility": {"label": {"@path": "name"}}},
    ]);
    let mut processor = built(
        components,
        json!({"items": [{"name": "x"}, {"name": "y"}], "name": "outer"}),
    );
    let labels = |p: &MessageProcessor| -> Vec<Option<String>> {
        match root_of(p).prop("children") {
            Some(Prop::Nodes(ids)) => ids
                .iter()
                .map(|id| {
                    p.node("s", *id)
                        .unwrap()
                        .accessibility
                        .clone()
                        .unwrap()
                        .label
                })
                .collect(),
            other => panic!("no children: {other:?}"),
        }
    };
    assert_that!(labels(&processor)).is_equal_to(vec![Some("x".to_owned()), Some("y".to_owned())]);
    let outcome = processor.handle(&set("/items/1/name", json!("z"))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
    assert_that!(labels(&processor)).is_equal_to(vec![Some("x".to_owned()), Some("z".to_owned())]);
    // The root-level `/name` is not what an item reads.
    let outcome = processor.handle(&set("/name", json!("other"))).unwrap();
    assert_that!(outcome.changes.nodes.is_empty()).is_true();
}

#[test]
fn watcher_count_counts_what_nodes_read_and_falls_to_zero_on_dispose() {
    let mut processor = built(
        json!([{"id": "root", "component": "Text", "text": {"@path": "/t"},
                "accessibility": {"label": {"@path": "/l"}}}]),
        json!({"t": "a", "l": "b"}),
    );
    assert_that!(processor.watcher_count()).is_equal_to(2);
    processor.dispose_surface("s");
    assert_that!(processor.watcher_count()).is_equal_to(0);
}

#[test]
fn watcher_count_includes_the_shape_a_template_reads() {
    let processor = built(
        json!([{"id": "root", "component": "Column",
                "children": {"path": "/items", "componentId": "row"}},
               {"id": "row", "component": "Text", "text": "t"}]),
        json!({"items": [1]}),
    );
    assert_that!(processor.watcher_count()).is_equal_to(1);
}

#[test]
fn node_accessibility_unset_path_reads_as_absent() {
    let processor = built(
        json!([with(Some(json!({
            "label": {"@path": "/missing"}, "hidden": {"@path": "/missing"}
        })))]),
        json!({}),
    );
    let accessibility = root_of(&processor).accessibility.clone().unwrap();
    assert_that!(accessibility.label).is_none();
    assert_that!(accessibility.hidden).is_none();
}

#[test]
fn node_accessibility_failed_call_reads_as_absent() {
    let mut processor = processor(true);
    let created = processor
        .handle(&create(json!([bound("label", ask())]), json!({})))
        .unwrap();
    let id = sent(&created)[0]["callAgentFunction"]["functionCallId"]
        .as_str()
        .expect("a call id")
        .to_owned();
    let outcome = processor
        .handle(&crate::processor::host_support::failure(
            &id,
            "UNAVAILABLE",
            "down",
        ))
        .unwrap();
    assert_that!(label_of(&processor)).is_none();
    assert_that!(
        named(&outcome)
            .iter()
            .all(|(_, accessibility)| !accessibility)
    )
    .is_true();
}

#[test]
fn node_accessibility_hidden_call_waits_then_answers() {
    let mut processor = processor(true);
    let created = processor
        .handle(&create(json!([bound("hidden", ask())]), json!({})))
        .unwrap();
    let id = sent(&created)[0]["callAgentFunction"]["functionCallId"]
        .as_str()
        .expect("a call id")
        .to_owned();
    let hidden = |p: &MessageProcessor| root_of(p).accessibility.clone().unwrap().hidden;
    assert_that!(hidden(&processor)).is_none();
    let outcome = processor.handle(&answer(&id, json!(true))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
    assert_that!(hidden(&processor)).is_equal_to(Some(true));
}

#[test]
fn handle_rebinding_a_label_to_another_path_names_accessibility() {
    let mut processor = built(
        json!([bound("label", json!({"@path": "/a"}))]),
        json!({"a": "x", "b": "y"}),
    );
    let outcome = processor
        .handle(&replace(bound("label", json!({"@path": "/b"}))))
        .unwrap();
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
    assert_that!(label_of(&processor)).is_equal_to(Some("y".to_owned()));
    // The old path is no longer watched, the new one is.
    assert_that!(
        processor
            .handle(&set("/a", json!("z")))
            .unwrap()
            .changes
            .nodes
            .is_empty()
    )
    .is_true();
    let outcome = processor.handle(&set("/b", json!("w"))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
}

#[test]
fn node_accessibility_of_an_unknown_type_follows_its_path() {
    let mut processor = processor(true);
    let widget = json!({"id": "root", "component": "Widget",
        "accessibility": {"label": {"@path": "/l"}}});
    processor
        .handle(&create(json!([widget]), json!({"l": "a"})))
        .unwrap();
    assert_that!(label_of(&processor)).is_equal_to(Some("a".to_owned()));
    let outcome = processor.handle(&set("/l", json!("b"))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
    assert_that!(label_of(&processor)).is_equal_to(Some("b".to_owned()));
}

#[test]
fn node_accessibility_of_a_declaring_catalog_is_not_also_a_prop() {
    let common = json!({"id": "root", "component": "Common", "text": "t",
        "accessibility": {"label": {"@path": "/l"}}});
    let mut processor = built(json!([common]), json!({"l": "a"}));
    assert_that!(root_of(&processor).prop("accessibility")).is_none();
    assert_that!(label_of(&processor)).is_equal_to(Some("a".to_owned()));
    let outcome = processor.handle(&set("/l", json!("b"))).unwrap();
    assert_that!(named(&outcome)).is_equal_to(accessibility_only());
    assert_that!(root_of(&processor).prop("accessibility")).is_none();
}

#[test]
fn node_accessibility_only_change_sets_the_field_and_leaves_props_empty() {
    let mut processor = built(
        json!([bound("label", json!({"@path": "/l"}))]),
        json!({"l": "a"}),
    );
    let outcome = processor.handle(&set("/l", json!("b"))).unwrap();
    let [
        NodeChange::Updated {
            props,
            accessibility,
            metadata,
            validation,
            ..
        },
    ] = outcome.changes.nodes.as_slice()
    else {
        panic!("one Updated expected: {:?}", outcome.changes.nodes);
    };
    assert_that!(*accessibility).is_true();
    assert_that!(props.iter().any(|name| name == "accessibility")).is_false();
    assert_that!(props.is_empty()).is_true();
    assert_that!(*metadata || *validation).is_false();
}

#[test]
fn node_accessibility_failed_hidden_call_reads_as_not_hidden() {
    let mut processor = processor(true);
    let created = processor
        .handle(&create(json!([bound("hidden", ask())]), json!({})))
        .unwrap();
    let id = sent(&created)[0]["callAgentFunction"]["functionCallId"]
        .as_str()
        .expect("a call id")
        .to_owned();
    let hidden = |p: &MessageProcessor| root_of(p).accessibility.clone().unwrap().hidden;
    assert_that!(hidden(&processor)).is_none();
    processor
        .handle(&crate::processor::host_support::failure(
            &id,
            "UNAVAILABLE",
            "down",
        ))
        .unwrap();
    assert_that!(hidden(&processor)).is_none();
}

#[test]
fn watcher_count_counts_a_path_once_per_read() {
    let processor = built(
        json!([{"id": "root", "component": "Text", "text": {"@path": "/l"},
                "accessibility": {"label": {"@path": "/l"}, "description": {"@path": "/l"}}}]),
        json!({"l": "a"}),
    );
    assert_that!(processor.watcher_count()).is_equal_to(3);
}

#[test]
fn watcher_count_does_not_count_a_waiting_call() {
    let mut processor = processor(true);
    processor
        .handle(&create(json!([bound("label", ask())]), json!({})))
        .unwrap();
    assert_that!(processor.watcher_count()).is_equal_to(0);
}

#[test]
fn watcher_count_falls_when_an_update_drops_an_accessibility_binding() {
    let mut processor = built(
        json!([with(Some(
            json!({"label": {"@path": "/l"}, "description": {"@path": "/l"}})
        ))]),
        json!({"l": "a"}),
    );
    assert_that!(processor.watcher_count()).is_equal_to(2);
    processor
        .handle(&replace(with(Some(json!({"label": {"@path": "/l"}})))))
        .unwrap();
    assert_that!(processor.watcher_count()).is_equal_to(1);
    processor.handle(&replace(with(None))).unwrap();
    assert_that!(processor.watcher_count()).is_equal_to(0);
}
