use speculoos::prelude::*;

use super::*;
use crate::case::parse_suite;

/// A case on the empty fixture running `steps`, expecting no node at first.
fn on_empty(steps: &str) -> Case {
    let yaml = format!(
        "- name: t\n  action: resolve_nodes\n  fixture: test_data/node/empty.yaml\n  \
         expect: {{nodes: {{}}}}\n  steps:\n{steps}"
    );
    parse_suite("core/x.yaml", &yaml).unwrap().remove(0)
}

const ROOT_TEXT: &str = "    - op: update_components\n      \
    components: [{id: root, component: Text, text: Hello}]\n      expect:\n        \
    nodes: {root: {component_id: root, type: Text, state: resolved, data_path: /, \
    props: {text: {value: Hello, writable: false}}}}\n        emissions: {}\n";

#[test]
fn run_upgraded_mounts_a_root_and_checks_its_fields() {
    assert_that!(run_upgraded(&on_empty(ROOT_TEXT))).is_ok();
}

#[test]
fn run_on_a_v0_9_1_fixture_is_refused() {
    assert_that!(run(&on_empty(ROOT_TEXT))).is_err();
}

#[test]
fn a_prop_differing_from_the_expectation_fails_the_step() {
    let wrong = ROOT_TEXT.replace("value: Hello", "value: Bye");
    let err = run_upgraded(&on_empty(&wrong)).unwrap_err();
    assert_that!(err).contains("prop 'text'");
}

#[test]
fn an_unlisted_mounted_node_fails_the_step() {
    let wrong = ROOT_TEXT.replace("nodes: {root:", "nodes: {extra: {}, root:");
    let err = run_upgraded(&on_empty(&wrong)).unwrap_err();
    assert_that!(err).contains("the nodes mounted are");
}

#[test]
fn a_step_without_emissions_means_no_retained_node_emitted() {
    let silent = ROOT_TEXT.replace("        emissions: {}\n", "");
    assert_that!(run_upgraded(&on_empty(&silent))).is_ok();
    let loud = ROOT_TEXT.replace("emissions: {}", "emissions: {root: 1}");
    let err = run_upgraded(&on_empty(&loud)).unwrap_err();
    assert_that!(err).contains("emissions are");
}

#[test]
fn removing_the_root_destroys_it_once_at_its_last_address() {
    let steps = format!(
        "{ROOT_TEXT}    - op: remove_component\n      component_id: root\n      expect: \
         {{nodes: {{}}, emissions: {{}}, destroyed: {{root: 1}}}}\n"
    );
    assert_that!(run_upgraded(&on_empty(&steps))).is_ok();
    let missed = steps.replace("destroyed: {root: 1}", "destroyed: {}");
    let err = run_upgraded(&on_empty(&missed)).unwrap_err();
    assert_that!(err).contains("destroyed are");
}

#[test]
fn a_data_expectation_reads_the_surface_data_model() {
    let steps = "    - op: set_data\n      path: /greeting\n      value: Hi\n      expect: \
                 {nodes: {}, emissions: {}, data: {/greeting: Hi}}\n";
    assert_that!(run_upgraded(&on_empty(steps))).is_ok();
    let err = run_upgraded(&on_empty(
        &steps.replace("data: {/greeting: Hi}", "data: {/greeting: No}"),
    ))
    .unwrap_err();
    assert_that!(err).contains("data /greeting");
}

#[test]
fn an_unknown_op_fails() {
    let err = run_upgraded(&on_empty(
        "    - op: shout\n      expect: {nodes: {}, emissions: {}}\n",
    ))
    .unwrap_err();
    assert_that!(err).contains("unknown op 'shout'");
}

#[test]
fn a_step_key_its_op_does_not_read_fails() {
    let steps = "    - op: dispose\n      path: /x\n      expect: {nodes: {}, emissions: {}}\n";
    let err = run_upgraded(&on_empty(steps)).unwrap_err();
    assert_that!(err).contains("Unknown key 'path'");
}

/// A `process_messages` step on the v1.0 wire carrying `updates`, the `components` of each, then `expect`.
fn batch(updates: &[&str], expect: &str) -> String {
    let messages: Vec<String> = updates
        .iter()
        .map(|components| {
            format!(
                "{{version: v0.9, updateComponents: {{surfaceId: s, components: {components}}}}}"
            )
        })
        .collect();
    format!(
        "    - op: process_messages\n      messages: [{}]\n      expect: {{{expect}}}\n",
        messages.join(", ")
    )
}

const TEXT_A: &str = "[{id: root, component: Text, text: A}]";
const TEXT_B: &str = "[{id: root, component: Text, text: B}]";
const CARD: &str = "[{id: root, component: Card, child: l}, {id: l, component: Text, text: X}]";

#[test]
fn process_messages_applies_each_message_in_order() {
    let steps = batch(
        &[TEXT_A, TEXT_B],
        "nodes: {root: {props: {text: {value: B, writable: false}}}}, emissions: {}",
    );
    assert_that!(run_upgraded(&on_empty(&steps))).is_ok();
}

#[test]
fn dispose_destroys_the_tree_and_counts_each_node_once() {
    let steps = format!(
        "{ROOT_TEXT}    - op: dispose\n      expect: {{nodes: {{}}, destroyed: {{root: 1}}}}\n"
    );
    assert_that!(run_upgraded(&on_empty(&steps))).is_ok();
    let err = run_upgraded(&on_empty(
        &steps.replace("destroyed: {root: 1}", "destroyed: {}"),
    ))
    .unwrap_err();
    assert_that!(err).contains("destroyed are");
}

#[test]
fn same_nodes_holds_for_a_node_an_update_left_in_place() {
    let steps = format!(
        "{ROOT_TEXT}{}",
        batch(
            &[TEXT_B],
            "nodes: {root: {}}, emissions: {root: 1}, same_nodes: [root]"
        )
    );
    assert_that!(run_upgraded(&on_empty(&steps))).is_ok();
}

#[test]
fn same_nodes_fails_for_a_node_the_step_made() {
    let steps = ROOT_TEXT.replace("emissions: {}", "same_nodes: [root]");
    let err = run_upgraded(&on_empty(&steps)).unwrap_err();
    assert_that!(err).contains("'root' is not the node it was");
}

#[test]
fn same_nodes_fails_for_a_node_the_step_replaced() {
    let steps = format!(
        "{ROOT_TEXT}{}",
        batch(
            &[CARD],
            "nodes: {root: {}, root/child: {}}, same_nodes: [root], destroyed: {root: 1}"
        )
    );
    let err = run_upgraded(&on_empty(&steps)).unwrap_err();
    assert_that!(err).contains("'root' is not the node it was");
}

#[test]
fn replaced_nodes_holds_for_a_component_whose_type_changed() {
    let steps = format!(
        "{ROOT_TEXT}{}",
        batch(
            &[CARD],
            "nodes: {root: {type: Card}, root/child: {}}, replaced_nodes: [root], \
             destroyed: {root: 1}"
        )
    );
    assert_that!(run_upgraded(&on_empty(&steps))).is_ok();
}

#[test]
fn replaced_nodes_fails_for_a_node_left_in_place() {
    let steps = format!(
        "{ROOT_TEXT}{}",
        batch(
            &[TEXT_B],
            "nodes: {root: {}}, emissions: {root: 1}, replaced_nodes: [root]"
        )
    );
    let err = run_upgraded(&on_empty(&steps)).unwrap_err();
    assert_that!(err).contains("'root' was not replaced");
}

#[test]
fn an_address_list_that_is_not_strings_fails() {
    let steps = ROOT_TEXT.replace("emissions: {}", "same_nodes: [1]");
    let err = run_upgraded(&on_empty(&steps)).unwrap_err();
    assert_that!(err).contains("`same_nodes` must be a list of addresses");
}

#[test]
fn created_emissions_counts_the_updates_a_later_message_made_to_a_new_node() {
    let two = |count: u32| {
        batch(
            &[TEXT_A, TEXT_B],
            &format!("nodes: {{root: {{}}}}, created_emissions: {{root: {count}}}"),
        )
    };
    assert_that!(run_upgraded(&on_empty(&two(1)))).is_ok();
    let err = run_upgraded(&on_empty(&two(2))).unwrap_err();
    assert_that!(err).contains("created_emissions are");
}

#[test]
fn created_emissions_names_no_node_the_step_did_not_make() {
    let steps = format!(
        "{ROOT_TEXT}{}",
        batch(
            &[TEXT_B],
            "nodes: {root: {}}, emissions: {root: 1}, created_emissions: {root: 1}"
        )
    );
    let err = run_upgraded(&on_empty(&steps)).unwrap_err();
    assert_that!(err).contains("'root' was not created by the step");
}

#[test]
fn metadata_emissions_are_counted_per_retained_node() {
    let steps = ROOT_TEXT.replace("emissions: {}", "metadata_emissions: {}");
    assert_that!(run_upgraded(&on_empty(&steps))).is_ok();
    let wrong = ROOT_TEXT.replace("emissions: {}", "metadata_emissions: {root: 1}");
    let err = run_upgraded(&on_empty(&wrong)).unwrap_err();
    assert_that!(err).contains("metadata_emissions are");
}

#[test]
fn errors_are_the_codes_and_surfaces_a_step_reported() {
    let none = ROOT_TEXT.replace("emissions: {}", "errors: []");
    assert_that!(run_upgraded(&on_empty(&none))).is_ok();
    let wrong = ROOT_TEXT.replace("emissions: {}", "errors: [{code: NO_SUCH, surfaceId: s}]");
    let err = run_upgraded(&on_empty(&wrong)).unwrap_err();
    assert_that!(err).contains("errors are");
}

#[test]
fn a_node_made_and_destroyed_by_one_step_is_not_counted() {
    let steps = batch(
        &[TEXT_A, CARD],
        "nodes: {root: {type: Card}, root/child: {}}, destroyed: {}",
    );
    assert_that!(run_upgraded(&on_empty(&steps))).is_ok();
}

#[test]
fn run_resolves_a_v1_fixture_as_written() {
    let yaml = "- name: t\n  action: resolve_nodes\n  fixture: test_data/node/metadata.yaml\n  \
                expect: {nodes: {root: {type: Card}, root/child: {type: Button}, \
                root/child/child: {type: Text}}}\n";
    let case = parse_suite("core/x.yaml", yaml).unwrap().remove(0);
    assert_that!(run(&case)).is_ok();
}

#[test]
fn a_malformed_step_fails_before_its_operation_runs() {
    let steps = "    - op: set_data\n      path: /x\n      value: 1\n      surprise: 1\n      \
                 expect: {nodes: {}}\n";
    let err = run_upgraded(&on_empty(steps)).unwrap_err();
    assert_that!(err).contains("Unknown key 'surprise'");
}

/// A case on the v1.0 metadata fixture (a button `root/child` whose action saves `name`).
fn on_button(steps: &str) -> Case {
    let yaml = format!(
        "- name: t\n  action: resolve_nodes\n  fixture: test_data/node/metadata.yaml\n  \
         expect: {{nodes: {{root: {{}}, root/child: {{}}, root/child/child: {{}}}}}}\n  \
         steps:\n{steps}"
    );
    parse_suite("core/x.yaml", &yaml).unwrap().remove(0)
}

const SAVE_EVENT: &str = "{name: save, source_component_id: button, context: {name: Ada}}";

fn invoke(extra: &str, expect: &str) -> String {
    format!(
        "    - op: invoke\n      node: root/child\n      property: action\n{extra}      expect: \
         {{nodes: {{root: {{}}, root/child: {{}}, root/child/child: {{}}}}, {expect}}}\n"
    )
}

#[test]
fn invoke_checks_the_events_it_sent() {
    let steps = invoke("", &format!("events: [{SAVE_EVENT}]"));
    assert_that!(run(&on_button(&steps))).is_ok();
}

#[test]
fn invoke_with_metadata_sends_it_with_the_event() {
    let with = "      metadata: {extensions: {com_example_attestation: signed}}\n";
    let event = "{name: save, source_component_id: button, context: {name: Ada}, \
                 metadata: {extensions: {com_example_attestation: signed}}}";
    assert_that!(run(&on_button(&invoke(
        with,
        &format!("events: [{event}]")
    ))))
    .is_ok();
    let err = run(&on_button(&invoke(
        with,
        &format!("events: [{SAVE_EVENT}]"),
    )))
    .unwrap_err();
    assert_that!(err).contains("events are");
}

#[test]
fn an_event_that_differs_fails_the_step() {
    let wrong = SAVE_EVENT.replace("Ada", "Grace");
    let err = run(&on_button(&invoke("", &format!("events: [{wrong}]")))).unwrap_err();
    assert_that!(err).contains("events are");
}

#[test]
fn a_step_without_events_expects_none_sent() {
    let err = run(&on_button(&invoke("", "emissions: {}"))).unwrap_err();
    assert_that!(err).contains("events are");
}

#[test]
fn an_event_key_the_harness_does_not_read_fails() {
    let err = run(&on_button(&invoke(
        "",
        "events: [{name: save, surprise: 1}]",
    )))
    .unwrap_err();
    assert_that!(err).contains("Unknown key 'surprise'");
}

#[test]
fn invoke_names_a_mounted_node() {
    let steps = invoke("", "events: []").replace("node: root/child", "node: nowhere");
    let err = run(&on_button(&steps)).unwrap_err();
    assert_that!(err).contains("'nowhere' is not a mounted node");
}

#[test]
fn invoke_needs_a_node_and_a_property() {
    for key in ["node: root/child\n", "property: action\n"] {
        let steps = invoke("", "events: []").replace(&format!("      {key}"), "");
        let err = run(&on_button(&steps)).unwrap_err();
        assert_that!(err).contains("`invoke` needs");
    }
}

#[test]
fn invoke_on_a_property_that_is_no_action_is_refused() {
    let steps = invoke("", "events: []").replace("property: action", "property: child");
    let err = run(&on_button(&steps)).unwrap_err();
    assert_that!(err).contains("`invoke` was refused");
}

const OPEN_URL: &str = "    - op: update_components\n      components:\n        - id: root\n          \
    component: Button\n          child: label\n          action:\n            functionCall: \
    {call: openUrl, args: {url: \"https://example.test\"}}\n      expect: {nodes: {root: {}, \
    root/child: {}}, emissions: {root: 1}}\n";

fn open_url(functions: &str) -> String {
    format!(
        "{OPEN_URL}    - op: invoke\n      node: root\n      property: action\n      expect: \
         {{nodes: {{root: {{}}, root/child: {{}}}}, {functions}}}\n"
    )
}

fn on_label(steps: &str) -> Case {
    let yaml = format!(
        "- name: t\n  action: resolve_nodes\n  fixture: test_data/node/action.yaml\n  \
         expect: {{nodes: {{root: {{}}, root/child: {{}}}}}}\n  steps:\n{steps}"
    );
    parse_suite("core/x.yaml", &yaml).unwrap().remove(0)
}

#[test]
fn invoke_checks_the_urls_openurl_opened() {
    let right = "functions: [{name: openUrl, args: {url: \"https://example.test\"}}]";
    assert_that!(run_upgraded(&on_label(&open_url(right)))).is_ok();
    let wrong = right.replace("example.test", "other.test");
    let err = run_upgraded(&on_label(&open_url(&wrong))).unwrap_err();
    assert_that!(err).contains("functions are");
    let err = run_upgraded(&on_label(&open_url("emissions: {}"))).unwrap_err();
    assert_that!(err).contains("functions are");
}

#[test]
fn a_function_call_that_runs_sends_no_event() {
    let right = "functions: [{name: openUrl, args: {url: \"https://example.test\"}}], events: []";
    assert_that!(run_upgraded(&on_label(&open_url(right)))).is_ok();
}
