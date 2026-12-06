use rstest::rstest;
use speculoos::prelude::*;

use super::*;
use crate::case::parse_suite;

fn case(yaml: &str) -> Case {
    parse_suite("core/x.yaml", yaml).unwrap().remove(0)
}

/// A growth case on the basic catalog: a root holding `n` children, then one message per child.
fn growth(config: &str, sizes: &str, max_ratio: &str) -> Case {
    case(&format!(
        r#"
- name: t
  action: measure_growth
  protocolVersion: "1.0"
  catalogPaths: ["catalogs/basic/v1/catalog.json"]
  args: {{validation_config: {config}}}
  operation: process_messages
  payload:
    - '[{{"version": "1.0", "createSurface": {{"surfaceId": "s1", "catalogId": "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json"}}}}, {{"version": "1.0", "updateComponents": {{"surfaceId": "s1", "components": [{{"id": "root", "component": "Column", "children": ['
    - repeat: '"item_{{i}}"'
      separator: ", "
    - ']}}]}}}}, '
    - repeat: '{{"version": "1.0", "updateComponents": {{"surfaceId": "s1", "components": [{{"id": "item_{{i}}", "component": "Text", "text": "Item {{i}}"}}]}}}}'
      separator: ", "
    - "]"
  sizes: {sizes}
  max_ratio: {max_ratio}
"#
    ))
}

#[rstest]
#[case::skipped_by_default("measure_growth", false, Some(UNTIMED))]
#[case::run_when_timing_is_on("measure_growth", true, None)]
#[case::other_actions_run_regardless("process_messages", false, None)]
fn skip_reason_is_a_timing_case_without_timing(
    #[case] action: &str,
    #[case] timing: bool,
    #[case] expected: Option<&str>,
) {
    let case = case(&format!("- {{name: t, action: {action}}}"));
    assert_that!(skip_reason(&case, timing)).is_equal_to(expected);
}

#[rstest]
#[case::relaxed("relaxed")]
#[case::none("none")]
fn run_accepts_a_payload_that_grows_within_the_limit(#[case] config: &str) {
    assert_that!(run(&growth(config, "[10, 40]", "1000"))).is_ok();
}

#[test]
fn run_fails_a_payload_that_grows_past_the_limit() {
    // 10 times the work cannot take at most 1.5 times as long.
    let message = run(&growth("relaxed", "[20, 200]", "1.5")).unwrap_err();
    assert_that!(message.contains("times as long")).is_true();
}

#[test]
fn run_refuses_a_payload_the_processor_refuses() {
    let mut refused = growth("none", "[2, 8]", "1000");
    refused
        .body
        .insert("catalogPaths".to_owned(), serde_json::json!([]));
    let message = run(&refused).unwrap_err();
    assert_that!(message.starts_with("core/x.yaml")).is_true();
    assert_that!(message.contains("catalog")).is_true();
}

#[test]
fn spec_reads_the_unmodified_case() {
    // The control of the refusals below: each one changes this case in one way.
    assert_that!(Spec::read(&growth("relaxed", "[10, 40]", "1000"), "at")).is_ok();
}

#[rstest]
#[case::operation("operation: process_messages", "operation: compile", "`operation`")]
#[case::config(
    "validation_config: relaxed",
    "validation_config: strict",
    "validation_config"
)]
#[case::sizes("sizes: [10, 40]", "sizes: [40, 10]", "`sizes`")]
#[case::ratio("max_ratio: 1000", "max_ratio: 1", "`max_ratio`")]
#[case::extra_key(
    "  sizes: [10, 40]",
    "  sizes: [10, 40]\n  chunk_size: 3",
    "chunk_size"
)]
fn spec_refuses_a_case_it_cannot_read(#[case] from: &str, #[case] to: &str, #[case] names: &str) {
    let yaml = "- name: t\n  action: measure_growth\n  protocolVersion: \"1.0\"\n  \
         args: {validation_config: relaxed}\n  operation: process_messages\n  \
         payload: [\"[]\"]\n  sizes: [10, 40]\n  max_ratio: 1000\n"
        .to_string();
    assert_that!(yaml.contains(from)).is_true();
    let changed = case(&yaml.replace(from, to));
    let message = Spec::read(&changed, "at").err().unwrap();
    assert_that!(message.contains(names))
        .named(&message)
        .is_true();
}

#[test]
fn the_upstream_cases_read_and_load_their_catalogs() {
    let root = crate::upstream_root().unwrap();
    let path = root.join("conformance/core/message_processor_scaling.yaml");
    let cases: Vec<Case> = crate::load_suite(&path, "core/message_processor_scaling.yaml")
        .unwrap()
        .into_iter()
        .filter(|case| case.action == "measure_growth")
        .collect();
    assert_that!(cases.len()).is_equal_to(3);
    for case in &cases {
        assert_that!(Spec::read(case, &case.at())).is_ok();
        assert_that!(catalogs::load(case)).is_ok();
    }
}
