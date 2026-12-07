use serde_json::json;
use speculoos::prelude::*;

use super::*;
use crate::Pointer;
use crate::rpc::CallFailure;

/// An outcome with one message, one settled call and one error, all carrying `tag`.
fn outcome(tag: &str) -> Outcome {
    Outcome {
        outbound: vec![RendererMessage::renderer_function_response(
            tag,
            Ok(json!(tag)),
        )],
        settled: vec![Settled {
            function_call_id: tag.to_owned(),
            surface_id: "main".to_owned(),
            result: Err(CallFailure::new("TIMEOUT", tag)),
        }],
        errors: vec![Error::function("f", tag)],
        changes: ChangeSet::default(),
    }
}

/// The ids of the messages `outcome` sends, in order.
fn sent(outcome: &Outcome) -> Vec<Value> {
    outcome
        .outbound
        .iter()
        .map(|message| message.to_json()["rendererFunctionResponse"]["functionCallId"].clone())
        .collect()
}

/// The ids of the calls `outcome` settles, with their failure messages, in order.
fn settled(outcome: &Outcome) -> Vec<(String, String)> {
    outcome
        .settled
        .iter()
        .map(|call| {
            let message = call.result.as_ref().err().map(CallFailure::message);
            (
                call.function_call_id.clone(),
                message.unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

/// The texts of the errors `outcome` reports, in order.
fn errors(outcome: &Outcome) -> Vec<String> {
    outcome.errors.iter().map(ToString::to_string).collect()
}

#[test]
fn outcome_default_is_empty() {
    let outcome = Outcome::default();

    assert_that!(outcome.outbound).is_empty();
    assert_that!(outcome.settled).is_empty();
    assert_that!(outcome.errors).is_empty();
}

#[test]
fn outcome_merge_appends_in_order() {
    let mut first = outcome("a");

    first.merge(outcome("b"));

    assert_that!(sent(&first)).is_equal_to(vec![json!("a"), json!("b")]);
    assert_that!(settled(&first)).is_equal_to(vec![
        ("a".to_owned(), "a".to_owned()),
        ("b".to_owned(), "b".to_owned()),
    ]);
    assert_that!(errors(&first)).is_equal_to(vec![
        "Function 'f': a".to_owned(),
        "Function 'f': b".to_owned(),
    ]);
}

#[test]
fn outcome_merge_of_an_empty_outcome_changes_nothing() {
    let mut first = outcome("a");

    first.merge(Outcome::default());

    assert_that!(sent(&first)).is_equal_to(vec![json!("a")]);
    assert_that!(settled(&first)).is_equal_to(vec![("a".to_owned(), "a".to_owned())]);
    assert_that!(errors(&first)).is_equal_to(vec!["Function 'f': a".to_owned()]);
}

#[test]
fn outcome_merge_into_an_empty_outcome_takes_everything() {
    let mut first = Outcome::default();

    first.merge(outcome("b"));

    assert_that!(sent(&first)).is_equal_to(vec![json!("b")]);
    assert_that!(settled(&first)).is_equal_to(vec![("b".to_owned(), "b".to_owned())]);
    assert_that!(errors(&first)).is_equal_to(vec!["Function 'f': b".to_owned()]);
}

#[test]
fn outcome_merge_appends_the_changes_in_order() {
    let full = |name: &str| ChangeSet {
        nodes: Vec::new(),
        paths: vec![(name.to_owned(), Pointer::parse("/p").unwrap())],
        created_surfaces: vec![name.to_owned()],
        deleted_surfaces: vec![name.to_owned()],
    };
    let mut first = Outcome {
        changes: full("a"),
        ..Outcome::default()
    };
    let second = Outcome {
        changes: full("b"),
        ..Outcome::default()
    };

    first.merge(second);

    let mut expected = full("a");
    expected.merge(full("b"));
    assert_that!(first.changes).is_equal_to(expected);
}
