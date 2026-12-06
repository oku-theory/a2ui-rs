use speculoos::prelude::*;

use super::super::run;
use super::super::tests::rpc;
use super::*;

/// A `callRendererFunction` of `playMedia` in `media_catalog`, then `rest` indented under the case.
fn play(rest: &str) -> Case {
    rpc(&format!(
        "  args:\n    message:\n      version: \"1.0\"\n      callRendererFunction:\n        \
         functionCallId: c1\n        callFunction:\n          \"@call\": playMedia\n          \
         catalogId: media_catalog\n          args: {{mediaId: v}}\n    functionMetadata:\n      \
         playMedia: {{allowedCallers: rendererOrAgent}}\n{rest}"
    ))
}

const PLAYING: &str = "  expect:\n    response:\n      version: \"1.0\"\n      \
    rendererFunctionResponse:\n        functionCallId: c1\n        value: {playing: true, timestamp: 0}\n";

#[test]
fn run_message_case_compares_the_single_response() {
    assert_that!(run(&play(PLAYING))).is_ok();
}

#[test]
fn run_response_value_differing_fails() {
    let wrong = play(&PLAYING.replace("playing: true", "playing: false"));
    assert_that!(run(&wrong))
        .is_err()
        .matches(|message| message.contains("value"));
}

#[test]
fn run_response_with_an_extra_key_fails() {
    let extra = play(&PLAYING.replace("timestamp: 0", "timestamp: 0, more: 1"));
    assert_that!(run(&extra)).is_err();
}

#[test]
fn run_error_response_matches_the_message_as_a_substring() {
    let unknown = rpc(
        "  args:\n    message:\n      version: \"1.0\"\n      callRendererFunction:\n        \
         functionCallId: c1\n        surfaceId: nowhere\n        callFunction:\n          \
         \"@call\": playMedia\n          catalogId: media_catalog\n    functionMetadata:\n      \
         playMedia: {allowedCallers: rendererOrAgent}\n  expect:\n    response:\n      \
         version: \"1.0\"\n      rendererFunctionResponse:\n        functionCallId: c1\n        \
         error: {code: INVALID_FUNCTION_CALL, message: nowhere}\n",
    );
    assert_that!(run(&unknown)).is_ok();
}

#[test]
fn run_response_missing_when_one_is_expected_fails() {
    let quiet = rpc(
        "  args:\n    message:\n      version: \"1.0\"\n      agentFunctionResponse:\n        \
         functionCallId: nobody\n        value: 1\n  expect:\n    response:\n      version: \"1.0\"\n",
    );
    assert_that!(run(&quiet)).is_err();
}

#[test]
fn run_unknown_response_expects_null_and_empty_outcome() {
    let ignored = rpc(
        "  args:\n    message:\n      version: \"1.0\"\n      agentFunctionResponse:\n        \
         functionCallId: nobody\n        value: 1\n  expect:\n    response: null\n",
    );
    assert_that!(run(&ignored)).is_ok();
}

#[test]
fn run_null_response_expected_but_one_sent_fails() {
    assert_that!(run(&play("  expect:\n    response: null\n"))).is_err();
}

#[test]
fn run_invalid_message_matches_expect_error_and_error_expectation() {
    let invalid = rpc(
        "  args:\n    message:\n      version: \"1.0\"\n      callRendererFunction:\n        \
         functionCallId: c9\n  expect:\n    error:\n      code: INVALID_FUNCTION_CALL\n      \
         functionCallId: c9\n      message: callFunction\n  expectError:\n    category: \
         ValidationError\n    functionCallId: c9\n",
    );
    assert_that!(run(&invalid)).is_ok();
}

#[test]
fn run_error_expected_but_the_message_is_accepted_fails() {
    let accepted = play("  expectError: {category: ValidationError}\n");
    assert_that!(run(&accepted))
        .is_err()
        .matches(|message| message.contains("expected an error"));
}

#[test]
fn run_error_raised_but_not_expected_fails() {
    let invalid = rpc(
        "  args:\n    message:\n      version: \"1.0\"\n      callRendererFunction:\n        \
         functionCallId: c9\n  expect:\n    response: null\n",
    );
    assert_that!(run(&invalid)).is_err();
}

#[test]
fn run_user_activation_that_is_not_a_boolean_fails() {
    let odd = play("    userActivationPresent: yes please\n");
    assert_that!(run(&odd))
        .is_err()
        .matches(|message| message.contains("userActivationPresent"));
}

#[test]
fn run_surface_data_is_the_context_of_the_arguments() {
    let bound = rpc(
        "  args:\n    surfaceId: s\n    dataModel: {media: {id: v1}}\n    message:\n      \
         version: \"1.0\"\n      callRendererFunction:\n        functionCallId: c1\n        \
         surfaceId: s\n        callFunction:\n          \"@call\": echoArgs\n          \
         catalogId: media_catalog\n          args:\n            id: {\"@path\": /media/id}\n    \
         functionMetadata:\n      echoArgs: {allowedCallers: rendererOrAgent}\n  expect:\n    \
         response:\n      version: \"1.0\"\n      rendererFunctionResponse:\n        \
         functionCallId: c1\n        value: {id: v1}\n",
    );
    assert_that!(run(&bound)).is_ok();
}

#[test]
fn run_catalog_the_case_expects_unknown_stays_unregistered() {
    let missing = rpc(
        "  args:\n    message:\n      version: \"1.0\"\n      callRendererFunction:\n        \
         functionCallId: c1\n        callFunction:\n          \"@call\": playMedia\n          \
         catalogId: nowhere\n    functionMetadata:\n      playMedia: {allowedCallers: \
         rendererOrAgent}\n  expect:\n    response:\n      version: \"1.0\"\n      \
         rendererFunctionResponse:\n        functionCallId: c1\n        error: {code: \
         INVALID_FUNCTION_CALL, message: \"Catalog not found: nowhere\"}\n",
    );
    assert_that!(run(&missing)).is_ok();
}

#[test]
fn run_catalog_of_another_version_cannot_be_built() {
    let old = play("    catalogVersion: v0.9\n  expect: {}\n");
    assert_that!(run(&old))
        .is_err()
        .matches(|message| message.contains("0.9"));
}

#[test]
fn run_function_without_an_echo_implementation_fails() {
    let odd = rpc(
        "  args:\n    message: {version: \"1.0\"}\n    functionMetadata:\n      mystery: {}\n  \
         expect: {response: null}\n",
    );
    assert_that!(run(&odd))
        .is_err()
        .matches(|message| message.contains("mystery"));
}

#[test]
fn run_every_message_sent_validates_against_the_renderer_schema() {
    assert_that!(run(&play(PLAYING))).is_ok();
}

#[test]
fn run_a_case_expecting_nothing_fails() {
    assert_that!(run(&play("  expect: {}\n"))).is_err();
}
