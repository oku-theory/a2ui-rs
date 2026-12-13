use super::*;

#[test]
fn path_binding_reads_the_data_and_names_its_write_path() {
    let processor = built(
        json!([{"id": "root", "component": "Text", "text": {"@path": "/name"}}]),
        json!({"name": "Ada"}),
    );
    let text = root_of(&processor).prop("text").cloned();
    assert_that!(text).is_equal_to(Some(Prop::Binding {
        value: json!("Ada"),
        write: Some(Pointer::parse("/name").unwrap()),
    }));
}

#[test]
fn call_binding_is_read_only() {
    let processor = built(
        json!([{"id": "root", "component": "Text", "text": {"@call": "same", "args": {"value": {"@path": "/name"}}}}]),
        json!({"name": "Ada"}),
    );
    let text = root_of(&processor).prop("text").cloned();
    assert_that!(text).is_equal_to(Some(Prop::Binding {
        value: json!("Ada"),
        write: None,
    }));
}

#[rstest]
#[case::string_true(json!("True"), true)]
#[case::other_string(json!("hello"), false)]
#[case::nonzero(json!(-3), true)]
#[case::zero(json!(0), false)]
#[case::null(json!(null), false)]
#[case::validation_result(json!({"valid": true}), true)]
#[case::missing_path(Value::Null, false)]
fn boolean_binding_coerces(#[case] flag: Value, #[case] expected: bool) {
    let processor = built(
        json!([{"id": "root", "component": "Check", "value": {"@path": "/flag"}}]),
        json!({"flag": flag}),
    );
    let value = root_of(&processor).prop("value").cloned();
    assert_that!(value).is_equal_to(Some(Prop::Binding {
        value: json!(expected),
        write: Some(Pointer::parse("/flag").unwrap()),
    }));
}

#[test]
fn child_prop_holds_the_child_node() {
    let processor = built(
        json!([{"id": "root", "component": "Box", "child": "t"},
               {"id": "t", "component": "Text", "text": "hi"}]),
        json!({}),
    );
    let root = root_of(&processor);
    let inner = child(&processor, root, "child");
    assert_that!(inner.component_id.as_str()).is_equal_to("t");
    assert_that!(inner.id).is_not_equal_to(root.id);
}

#[test]
fn children_prop_lists_a_node_per_occurrence() {
    let processor = built(
        json!([{"id": "root", "component": "Column", "children": ["a", "a", "b"]},
               {"id": "a", "component": "Text", "text": "A"},
               {"id": "b", "component": "Text", "text": "B"}]),
        json!({}),
    );
    let Some(Prop::Nodes(ids)) = root_of(&processor).prop("children").cloned() else {
        panic!("no children");
    };
    let names: Vec<_> = ids
        .iter()
        .map(|id| processor.node("s", *id).unwrap().component_id.clone())
        .collect();
    assert_that!(names).is_equal_to(vec!["a".to_owned(), "a".to_owned(), "b".to_owned()]);
    assert_that!(ids[0]).is_not_equal_to(ids[1]);
}

#[test]
fn nested_array_positions_hold_binding_and_child_per_item() {
    let processor = built(
        json!([{"id": "root", "component": "Tabs", "tabs": [
                   {"title": "One", "child": "a"}, {"title": {"@path": "/t"}, "child": "b"}]},
               {"id": "a", "component": "Text", "text": "A"},
               {"id": "b", "component": "Text", "text": "B"}]),
        json!({"t": "Two"}),
    );
    let Some(Prop::List(tabs)) = root_of(&processor).prop("tabs").cloned() else {
        panic!("no tabs");
    };
    assert_that!(tabs.len()).is_equal_to(2);
    let Prop::Object(second) = &tabs[1] else {
        panic!("not an object");
    };
    assert_that!(second[0].clone()).is_equal_to((
        "title".to_owned(),
        Prop::Binding {
            value: json!("Two"),
            write: Some(Pointer::parse("/t").unwrap()),
        },
    ));
    let Prop::Node(id) = second[1].1 else {
        panic!("no child")
    };
    assert_that!(processor.node("s", id).unwrap().component_id.as_str()).is_equal_to("b");
}

#[test]
fn object_position_keeps_its_untyped_fields_as_plain() {
    let processor = built(
        json!([{"id": "root", "component": "Tabs", "tabs": [
                   {"title": {"@path": "/t"}, "key": "k1", "child": "a"}]},
               {"id": "a", "component": "Text", "text": "A"}]),
        json!({"t": "One"}),
    );
    let Some(Prop::List(tabs)) = root_of(&processor).prop("tabs").cloned() else {
        panic!("no tabs");
    };
    let Prop::Object(fields) = &tabs[0] else {
        panic!("not an object");
    };
    let names: Vec<&str> = fields.iter().map(|(name, _)| name.as_str()).collect();
    assert_that!(names).is_equal_to(vec!["title", "child", "key"]);
    assert_that!(fields[2].1.clone()).is_equal_to(Prop::Plain(json!("k1")));
}

#[test]
fn absent_child_is_a_pending_node() {
    let processor = built(
        json!([{"id": "root", "component": "Box", "child": "late"}]),
        json!({}),
    );
    let pending = child(&processor, root_of(&processor), "child");
    assert_that!(pending.state).is_equal_to(NodeState::Pending);
    assert_that!(pending.kind.clone()).is_none();
    assert_that!(pending.component_id.as_str()).is_equal_to("late");
    assert_that!(pending.props.is_empty()).is_true();
}

#[test]
fn unknown_type_is_a_placeholder_reported_once_on_the_surface() {
    let mut processor = processor(true);
    let outcome = processor
        .handle(&create(
            json!([{"id": "root", "component": "Box", "child": "w"},
                   {"id": "w", "component": "Widget", "label": "Hi"}]),
            json!({}),
        ))
        .unwrap();
    let root = root_of(&processor);
    let placeholder = child(&processor, root, "child");
    assert_that!(placeholder.state).is_equal_to(NodeState::UnknownType);
    assert_that!(placeholder.kind.as_deref()).is_equal_to(Some("Widget"));
    assert_that!(placeholder.props.is_empty()).is_true();
    assert_that!(outcome.errors.len()).is_equal_to(1);
    assert_that!(outcome.errors[0].code()).is_equal_to(ErrorCode::UnknownComponentType);
    assert_that!(outcome.errors[0].surface_id()).is_equal_to(Some("s"));
}

#[test]
fn action_prop_is_kept_as_sent() {
    let action = json!({"event": {"name": "go", "context": {"id": {"@path": "/id"}}}});
    let processor = built(
        json!([{"id": "root", "component": "Button", "action": action}]),
        json!({"id": 7}),
    );
    assert_that!(root_of(&processor).prop("action").cloned())
        .is_equal_to(Some(Prop::Action(action)));
}

#[test]
fn escaped_keys_of_a_plain_prop_are_unescaped() {
    let processor = built(
        json!([{"id": "root", "component": "Text", "text": "x", "variant": {"@@path": 1}}]),
        json!({}),
    );
    let variant = root_of(&processor).prop("variant").cloned();
    assert_that!(variant).is_equal_to(Some(Prop::Plain(json!({"@path": 1}))));
}
