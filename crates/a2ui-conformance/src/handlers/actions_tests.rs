use rstest::rstest;
use speculoos::prelude::*;

use a2ui_runtime::RendererMessage;
use serde_json::json;

use super::*;
use crate::case::parse_suite;

fn case(yaml: &str) -> Case {
    parse_suite("core/x.yaml", yaml).unwrap().remove(0)
}

/// A `dispatch_action` case named `t`, whose `body` lines are indented under it.
fn dispatch(body: &str) -> Case {
    case(&format!("- name: t\n  action: dispatch_action\n{body}"))
}

#[test]
fn run_event_name_and_context_match_passes() {
    let event = dispatch(
        "  actionPayload: {event: {name: go, context: {k: 1}}}\n  \
         expectDispatched: {name: go, context: {k: 1}}\n",
    );
    assert_that!(run(&event)).is_ok();
}

#[test]
fn run_dispatched_context_differing_fails_naming_the_key() {
    let event = dispatch(
        "  actionPayload: {event: {name: go, context: {k: 1}}}\n  \
         expectDispatched: {name: go, context: {k: 2}}\n",
    );
    assert_that!(run(&event))
        .is_err()
        .matches(|message| message.contains("context"));
}

#[test]
fn run_dispatched_null_with_an_action_sent_fails() {
    let event = dispatch("  actionPayload: {event: {name: go}}\n  expectDispatched: null\n");
    assert_that!(run(&event))
        .is_err()
        .matches(|message| message.contains("sent"));
}

#[test]
fn run_dispatched_expected_but_nothing_sent_fails() {
    let local = dispatch(
        "  actionPayload: {functionCall: {\"@call\": failingAction, args: {}}}\n  \
         expectDispatched: {name: go}\n  expectError: {code: EXECUTION_ERROR}\n",
    );
    assert_that!(run(&local))
        .is_err()
        .matches(|message| message.contains("no action"));
}

#[test]
fn run_missing_expect_dispatched_requires_that_nothing_is_sent() {
    let event = dispatch("  actionPayload: {event: {name: go}}\n");
    assert_that!(run(&event))
        .is_err()
        .matches(|message| message.contains("sent the action"));
}

#[test]
fn run_scope_resolves_relative_paths_and_the_index_of_its_last_number() {
    let scoped = dispatch(
        "  scope: /items/1\n  dataModel: {items: [{id: a}, {id: b}]}\n  actionPayload:\n    \
         event:\n      name: pick\n      context:\n        id: {\"@path\": id}\n        \
         at: {\"@call\": \"@index\"}\n  expectDispatched: {name: pick, context: {id: b, at: 1}}\n",
    );
    assert_that!(run(&scoped)).is_ok();
}

#[test]
fn run_source_component_and_surface_are_reported_in_the_message() {
    let named = dispatch(
        "  surfaceId: s1\n  sourceComponentId: btn\n  actionPayload: {event: {name: go}}\n  \
         expectDispatched: {name: go, surfaceId: s1, sourceComponentId: btn}\n",
    );
    assert_that!(run(&named)).is_ok();
}

#[test]
fn run_increment_counter_writes_the_data_model_and_sends_nothing() {
    let local = dispatch(
        "  dataModel: {count: 1}\n  actionPayload:\n    functionCall:\n      \"@call\": \
         incrementCounter\n      args: {path: /count, step: 2}\n  expectDataModel: {count: 3}\n  \
         expectDispatched: null\n",
    );
    assert_that!(run(&local)).is_ok();
}

#[test]
fn run_data_model_is_compared_whole_root() {
    let local = dispatch(
        "  dataModel: {count: 1, other: 7}\n  actionPayload:\n    functionCall:\n      \
         \"@call\": incrementCounter\n      args: {path: /count, step: 2}\n  \
         expectDataModel: {count: 3}\n  expectDispatched: null\n",
    );
    assert_that!(run(&local))
        .is_err()
        .matches(|message| message.contains("expectDataModel"));
}

#[rstest]
#[case::allowed("true", true)]
#[case::denied("false", false)]
fn run_open_url_needs_the_user_activation(#[case] activation: &str, #[case] passes: bool) {
    let open = dispatch(&format!(
        "  userActivation: {activation}\n  actionPayload:\n    functionCall:\n      \
         \"@call\": openUrl\n      args: {{url: \"https://example.com\"}}\n  \
         expectDispatched: null\n"
    ));
    assert_that!(run(&open).is_ok()).is_equal_to(passes);
}

#[test]
fn run_error_matches_code_surface_and_message_substring() {
    let denied = dispatch(
        "  surfaceId: main_surface\n  userActivation: false\n  actionPayload:\n    \
         functionCall:\n      \"@call\": openUrl\n      args: {url: \"https://example.com\"}\n  \
         expectDispatched: null\n  \
         expectError: {surfaceId: main_surface, message: openUrl, code: EXPRESSION_ERROR}\n",
    );
    assert_that!(run(&denied)).is_ok();
}

#[test]
fn run_error_expected_but_none_raised_fails() {
    let quiet = dispatch(
        "  actionPayload: {event: {name: go}}\n  expectDispatched: {name: go}\n  \
         expectError: {code: INVALID_ACTION}\n",
    );
    assert_that!(run(&quiet))
        .is_err()
        .matches(|message| message.contains("expected an error"));
}

#[test]
fn run_error_raised_but_not_expected_fails() {
    let failing = dispatch(
        "  actionPayload: {functionCall: {\"@call\": failingAction, args: {}}}\n  \
         expectDispatched: null\n",
    );
    assert_that!(run(&failing))
        .is_err()
        .matches(|message| message.contains("EXECUTION_ERROR"));
}

#[test]
fn run_error_by_category_matches_the_refused_dispatch() {
    let refused = dispatch(
        "  actionPayload: {event: {name: go}}\n  metadata: {extensions: {\"a-b\": 1}}\n  \
         expectError: {category: ValidationError}\n",
    );
    assert_that!(run(&refused)).is_ok();
}

#[test]
fn run_metadata_extensions_are_attached_to_the_action() {
    let tagged = dispatch(
        "  actionPayload: {event: {name: go}}\n  metadata: {extensions: {a_b: 1}}\n  \
         expectDispatched: {name: go, metadata: {extensions: {a_b: 1}}}\n",
    );
    assert_that!(run(&tagged)).is_ok();
}

#[test]
fn run_metadata_null_expects_no_envelope() {
    let tagged = dispatch(
        "  actionPayload: {event: {name: go}}\n  metadata: {extensions: {a_b: 1}}\n  \
         expectDispatched: {name: go, metadata: null}\n",
    );
    assert_that!(run(&tagged))
        .is_err()
        .matches(|message| message.contains("`metadata`"));
}

#[test]
fn run_unknown_case_key_fails() {
    let odd =
        dispatch("  actionPayload: {event: {name: go}}\n  expectDispatched: null\n  bogus: 1\n");
    assert_that!(run(&odd))
        .is_err()
        .matches(|message| message.contains("bogus"));
}

#[test]
fn run_unknown_dispatched_key_fails() {
    let odd = dispatch(
        "  actionPayload: {event: {name: go}}\n  expectDispatched: {name: go, bogus: 1}\n",
    );
    assert_that!(run(&odd))
        .is_err()
        .matches(|message| message.contains("bogus"));
}

#[test]
fn run_payload_missing_fails() {
    let bare = dispatch("  expectDispatched: null\n");
    assert_that!(run(&bare))
        .is_err()
        .matches(|message| message.contains("actionPayload"));
}

#[test]
fn check_error_dispatch_reporting_two_errors_fails() {
    let mut outcome = Outcome::default();
    outcome.errors.push(Error::function("a", "first"));
    outcome.errors.push(Error::function("b", "second"));
    let quiet = dispatch("  actionPayload: {event: {name: go}}\n");

    assert_that!(check_error(Ok(outcome), &quiet, "t"))
        .is_err()
        .matches(|message| message.contains("reported 2 errors"));
}

#[test]
fn check_dispatched_invalid_message_fails() {
    let mut outcome = Outcome::default();
    outcome.outbound.push(RendererMessage::call_agent_function(
        "main",
        "no-prefix",
        &serde_json::Map::new(),
    ));
    let quiet = dispatch("  actionPayload: {event: {name: go}}\n");

    assert_that!(check_dispatched(&outcome, &quiet, "t"))
        .is_err()
        .matches(|message| message.contains("is invalid"));
}

#[test]
fn run_every_message_sent_validates_against_the_renderer_schema() {
    let event = dispatch(
        "  actionPayload: {event: {name: go, userMessage: hi, context: {a: [1, 2]}}}\n  \
         expectDispatched: {name: go, userMessage: hi, context: {a: [1, 2]}}\n",
    );
    assert_that!(run(&event)).is_ok();
}

#[rstest]
#[case::checked("true")]
#[case::unchecked("false")]
fn run_timestamp_iso8601_accepts_the_clock_time(#[case] flag: &str) {
    let event = dispatch(&format!(
        "  actionPayload: {{event: {{name: go}}}}\n  \
         expectDispatched: {{name: go, timestampIso8601: {flag}}}\n"
    ));
    assert_that!(run(&event)).is_ok();
}

#[rstest]
#[case::malformed(json!({"timestamp": "yesterday"}), json!(true), "ISO 8601")]
#[case::absent(json!({}), json!(true), "ISO 8601")]
#[case::not_a_string(json!({"timestamp": 5}), json!(true), "ISO 8601")]
#[case::not_a_flag(json!({"timestamp": "1970-01-01T00:00:01Z"}), json!(5), "boolean")]
fn timestamp_rejects_what_is_not_a_utc_time(
    #[case] sent: Value,
    #[case] want: Value,
    #[case] message: &str,
) {
    assert_that!(timestamp(&sent, &want, "at"))
        .is_err()
        .matches(|error| error.contains(message));
}

#[test]
fn run_protocol_version_other_than_one_zero_fails() {
    let old = dispatch(
        "  protocolVersion: \"0.9\"\n  actionPayload: {event: {name: go}}\n  \
         expectDispatched: {name: go}\n",
    );
    assert_that!(run(&old))
        .is_err()
        .matches(|message| message.contains("protocolVersion"));
}

#[test]
fn run_expected_key_missing_from_the_sent_action_fails() {
    let event = dispatch(
        "  actionPayload: {event: {name: go}}\n  \
         expectDispatched: {name: go, userMessage: hi}\n",
    );
    assert_that!(run(&event))
        .is_err()
        .matches(|message| message.contains("`userMessage` is absent"));
}

#[rstest]
#[case::code("{code: INVALID_ACTION}", "code")]
#[case::surface("{surfaceId: other}", "surfaceId")]
#[case::message("{message: nothing}", "message")]
fn run_error_that_differs_from_the_expected_one_fails(#[case] wanted: &str, #[case] field: &str) {
    let failing = dispatch(&format!(
        "  actionPayload:\n    functionCall: {{\"@call\": failingAction, args: {{}}}}\n  \
         expectError: {wanted}\n"
    ));
    assert_that!(run(&failing))
        .is_err()
        .matches(|message| message.contains(field));
}

#[rstest]
#[case::last_number("/a/0/b/2", Some(2))]
#[case::plus_sign("/items/+1", None)]
#[case::object_key("/items/1/meta", Some(1))]
#[case::root("/", None)]
fn scope_index_is_the_last_canonical_number(#[case] scope: &str, #[case] index: Option<usize>) {
    let case = dispatch(&format!("  scope: {scope}\n"));
    assert_that!(super::scope(&case, "at").unwrap().index).is_equal_to(index);
}

#[rstest]
#[case::bad_pointer("  scope: items\n", "scope")]
#[case::non_string_scope("  scope: 5\n", "scope")]
#[case::bad_activation("  userActivation: \"yes\"\n", "userActivation")]
#[case::metadata_not_a_mapping("  metadata: [1]\n", "metadata")]
#[case::unknown_metadata_key("  metadata: {foo: 1}\n", "foo")]
#[case::extensions_not_a_mapping("  metadata: {extensions: []}\n", "extensions")]
#[case::non_string_surface("  surfaceId: 5\n", "surfaceId")]
#[case::dispatched_not_a_mapping("  expectDispatched: go\n", "expectDispatched")]
fn run_malformed_case_input_fails_naming_the_key(#[case] extra: &str, #[case] key: &str) {
    let bad = dispatch(&format!(
        "  actionPayload: {{event: {{name: go}}}}\n{extra}"
    ));
    assert_that!(run(&bad))
        .is_err()
        .matches(|message| message.contains(key));
}

#[test]
fn run_empty_metadata_sends_no_envelope() {
    let bare = dispatch(
        "  actionPayload: {event: {name: go}}\n  metadata: {}\n  expectDispatched: {name: go}\n",
    );
    assert_that!(run(&bare)).is_ok();
}

#[rstest]
#[case::missing_step("{path: /count}", "step")]
#[case::missing_path("{step: 1}", "path")]
#[case::text_value("{path: /text, step: 1}", "number")]
fn run_increment_counter_rejects_bad_input(#[case] args: &str, #[case] reason: &str) {
    let bad = dispatch(&format!(
        "  dataModel: {{text: a}}\n  actionPayload:\n    functionCall:\n      \
         \"@call\": incrementCounter\n      args: {args}\n  expectDispatched: null\n"
    ));
    assert_that!(run(&bad))
        .is_err()
        .matches(|message| message.contains(reason));
}
