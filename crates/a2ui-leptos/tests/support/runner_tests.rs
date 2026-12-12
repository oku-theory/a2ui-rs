use a2ui_conformance::{Case, parse_suite};
use serde_json::{Map, Value, json};
use speculoos::prelude::*;

use super::*;

fn adapter(steps_yaml: &str) -> Case {
    let text = format!(
        "- name: c\n  action: render_surface\n  protocolVersion: '1.0'\n  catalogPaths: [catalogs/basic/v1/catalog.json]\n  steps:\n{steps_yaml}"
    );
    parse_suite(ADAPTER_SUITE, &text).unwrap().remove(0)
}

fn adapter_steps(case: &Case) -> Result<Vec<Step>, String> {
    read_adapter(case).map(|read| read.steps)
}

fn a11y_steps(case: &Case) -> Result<Vec<AccessibilityStep>, String> {
    read_accessibility(case).map(|read| read.steps)
}

fn only_step(steps_yaml: &str) -> Step {
    adapter_steps(&adapter(steps_yaml)).unwrap().remove(0)
}

fn a11y(assertions_yaml: &str) -> Case {
    let text = format!(
        "- name: c\n  action: accessibility_check\n  protocolVersion: '1.0'\n  catalogPath: catalogs/basic/v1/catalog.json\n  messages: []\n  assertions:\n{assertions_yaml}"
    );
    parse_suite(ACCESSIBILITY_SUITE, &text).unwrap().remove(0)
}

#[test]
fn steps_process_messages_reads_the_messages() {
    let step = only_step("    - op: process_messages\n      messages: [{version: \"1.0\"}]\n");

    assert_that!(step.op).is_equal_to(Op::ProcessMessages {
        messages: vec![json!({"version": "1.0"})],
    });
}

#[test]
fn steps_user_input_reads_target_and_value() {
    let step = only_step("    - op: user_input\n      targetNode: f\n      inputValue: [opt_a]\n");

    assert_that!(step.op).is_equal_to(Op::UserInput {
        target: "f".to_owned(),
        value: json!(["opt_a"]),
    });
}

#[test]
fn steps_user_gesture_without_flag_has_activation() {
    let step = only_step("    - op: user_gesture\n      targetNode: b\n");

    assert_that!(step.op).is_equal_to(Op::UserGesture {
        target: "b".to_owned(),
        activation: true,
    });
}

#[test]
fn steps_programmatic_invoke_without_flag_has_no_activation() {
    let step = only_step("    - op: programmatic_invoke\n      targetNode: b\n");

    assert_that!(step.op).is_equal_to(Op::ProgrammaticInvoke {
        target: "b".to_owned(),
        activation: false,
    });
}

#[test]
fn steps_explicit_activation_flag_is_kept() {
    let step =
        only_step("    - op: user_gesture\n      targetNode: b\n      userActivation: false\n");

    assert_that!(step.op).is_equal_to(Op::UserGesture {
        target: "b".to_owned(),
        activation: false,
    });
}

#[test]
fn steps_unmount_surface_reads_its_assertions_in_canonical_order() {
    let step = only_step(
        "    - op: unmount_surface\n      expectActiveSubscriptions: 0\n      expectSurfaceRemoved: true\n",
    );

    assert_that!(step.op).is_equal_to(Op::UnmountSurface);
    assert_that!(step.expects)
        .is_equal_to(vec![Expect::SurfaceRemoved, Expect::ActiveSubscriptions(0)]);
}

#[test]
fn steps_reads_every_assertion_kind() {
    let step = only_step(concat!(
        "    - op: unmount_surface\n",
        "      expectViewTree: {id: root, type: Column}\n",
        "      expectDataModel: {a: 1}\n",
        "      expectActions: [{name: go}]\n",
        "      expectErrors: []\n",
        "      expectOutbound: [{version: \"1.0\"}]\n",
        "      expectThemeAbsent: true\n",
        "      expectAccessibilityTree: {b: {label: L}}\n",
        "      expectSameViewIdentity: [root]\n",
        "      expectNewViewIdentity: [root/children/0]\n",
        "      expectDisposedNodes: [old]\n",
        "      expectSurfaceRemoved: true\n",
        "      expectActiveSubscriptions: 3\n",
    ));

    assert_that!(step.expects).has_length(12);
    assert_that!(step.expects[1]).is_equal_to(Expect::DataModel(json!({"a": 1})));
    assert_that!(step.expects[8])
        .is_equal_to(Expect::NewViewIdentity(vec!["root/children/0".to_owned()]));
    assert_that!(step.expects[11]).is_equal_to(Expect::ActiveSubscriptions(3));
}

#[test]
fn steps_unknown_op_is_an_error() {
    let error = adapter_steps(&adapter("    - op: shake\n")).unwrap_err();

    assert_that!(error)
        .is_equal_to("core/adapter_conformance.yaml#c#steps/0: unknown op `shake`".to_owned());
}

#[test]
fn steps_unknown_step_key_is_an_error() {
    let error = adapter_steps(&adapter(
        "    - op: unmount_surface\n      expectNothing: true\n",
    ))
    .unwrap_err();

    assert_that!(error).contains("Unknown key 'expectNothing'");
}

#[test]
fn steps_key_of_another_op_is_an_error() {
    let error =
        adapter_steps(&adapter("    - op: unmount_surface\n      targetNode: b\n")).unwrap_err();

    assert_that!(error).contains("Unknown key 'targetNode'");
}

#[test]
fn steps_unknown_case_key_is_an_error() {
    let text = "- name: c\n  action: render_surface\n  protocolVersion: '1.0'\n  catalogPaths: [catalogs/basic/v1/catalog.json]\n  surface: {}\n  steps: []\n";
    let case = parse_suite(ADAPTER_SUITE, text).unwrap().remove(0);

    let error = adapter_steps(&case).unwrap_err();

    assert_that!(error).contains("Unknown key 'surface'");
}

#[test]
fn steps_false_theme_absent_is_an_error() {
    let error = adapter_steps(&adapter(
        "    - op: unmount_surface\n      expectThemeAbsent: false\n",
    ))
    .unwrap_err();

    assert_that!(error).contains("asserts nothing");
}

#[test]
fn steps_negative_subscription_count_is_an_error() {
    let error = adapter_steps(&adapter(
        "    - op: unmount_surface\n      expectActiveSubscriptions: -1\n",
    ))
    .unwrap_err();

    assert_that!(error).contains("is not a count");
}

#[test]
fn steps_user_input_without_value_is_an_error() {
    let error = adapter_steps(&adapter("    - op: user_input\n      targetNode: f\n")).unwrap_err();

    assert_that!(error).contains("needs an `inputValue`");
}

#[test]
fn accessibility_reads_rules_and_tree() {
    let case = a11y(
        "    axeCore: [button-name, aria-hidden-focus]\n    accessibilityTree: {b: {label: L}}\n",
    );

    let read = a11y_steps(&case).unwrap().remove(0);

    assert_that!(read.rules).is_equal_to(vec![AxeRule::ButtonName, AxeRule::AriaHiddenFocus]);
    assert_that!(Value::Object(read.tree)).is_equal_to(json!({"b": {"label": "L"}}));
}

#[test]
fn accessibility_unknown_rule_is_an_error() {
    let error = a11y_steps(&a11y("    axeCore: [region]\n")).unwrap_err();

    assert_that!(error).contains("axe rule `region` has no Rust checker");
}

#[test]
fn accessibility_unknown_assertion_key_is_an_error() {
    let error = a11y_steps(&a11y("    axeCore: []\n    colorContrast: true\n")).unwrap_err();

    assert_that!(error).contains("Unknown key 'colorContrast'");
}

#[test]
fn axe_rule_parse_reads_the_four_rules() {
    let rules: Vec<AxeRule> = [
        "button-name",
        "aria-valid-attr-value",
        "aria-allowed-attr",
        "aria-hidden-focus",
    ]
    .into_iter()
    .map(|id| AxeRule::parse(id).unwrap())
    .collect();

    assert_that!(rules).is_equal_to(vec![
        AxeRule::ButtonName,
        AxeRule::AriaValidAttrValue,
        AxeRule::AriaAllowedAttr,
        AxeRule::AriaHiddenFocus,
    ]);
}

#[test]
fn accessibility_with_steps_runs_the_steps() {
    let text = concat!(
        "- name: c\n  action: accessibility_check\n  protocolVersion: '1.0'\n  catalogPath: catalogs/basic/v1/catalog.json\n  messages: [{first: 1}]\n",
        "  assertions: {axeCore: [button-name], accessibilityTree: {b: {label: {path: /l}}}}\n",
        "  steps:\n",
        "    - messages: [{first: 1}]\n      assertions: {axeCore: [button-name]}\n",
        "    - messages: [{second: 2}]\n      assertions: {axeCore: [aria-hidden-focus]}\n",
    );
    let case = parse_suite(ACCESSIBILITY_SUITE, text).unwrap().remove(0);

    let read = a11y_steps(&case).unwrap();

    assert_that!(read).is_equal_to(vec![
        AccessibilityStep {
            messages: vec![json!({"first": 1})],
            rules: vec![AxeRule::ButtonName],
            tree: Map::new(),
        },
        AccessibilityStep {
            messages: vec![json!({"second": 2})],
            rules: vec![AxeRule::AriaHiddenFocus],
            tree: Map::new(),
        },
    ]);
}

#[test]
fn accessibility_unknown_rule_in_the_restated_top_block_is_an_error() {
    let text = concat!(
        "- name: c\n  action: accessibility_check\n  protocolVersion: '1.0'\n  catalogPath: catalogs/basic/v1/catalog.json\n  messages: []\n",
        "  assertions: {axeCore: [region]}\n",
        "  steps: [{messages: [], assertions: {axeCore: []}}]\n",
    );
    let case = parse_suite(ACCESSIBILITY_SUITE, text).unwrap().remove(0);

    let error = a11y_steps(&case).unwrap_err();

    assert_that!(error).contains("axe rule `region` has no Rust checker");
}

#[test]
fn accessibility_unknown_step_key_is_an_error() {
    let text = concat!(
        "- name: c\n  action: accessibility_check\n  protocolVersion: '1.0'\n  catalogPath: catalogs/basic/v1/catalog.json\n  messages: []\n",
        "  assertions: {axeCore: []}\n",
        "  steps: [{messages: [], assertions: {axeCore: []}, op: process_messages}]\n",
    );
    let case = parse_suite(ACCESSIBILITY_SUITE, text).unwrap().remove(0);

    let error = a11y_steps(&case).unwrap_err();

    assert_that!(error).contains("Unknown key 'op'");
}

#[test]
fn read_adapter_reads_the_setup() {
    let text = concat!(
        "- name: c\n  action: render_surface\n  protocolVersion: '1.0'\n",
        "  catalogPaths: [a.json, b.json]\n  catalogs: [{catalogId: x}]\n  strictMode: true\n",
        "  steps: [{op: unmount_surface}]\n",
    );
    let case = parse_suite(ADAPTER_SUITE, text).unwrap().remove(0);

    let read = read_adapter(&case).unwrap();

    assert_that!(read.protocol_version).is_equal_to("1.0".to_owned());
    assert_that!(read.catalog_paths).is_equal_to(vec!["a.json".to_owned(), "b.json".to_owned()]);
    let Value::Object(catalog) = json!({"catalogId": "x"}) else {
        panic!("a mapping");
    };
    assert_that!(read.catalogs).is_equal_to(vec![catalog]);
    assert_that!(read.strict).is_true();
}

#[test]
fn read_adapter_without_strict_mode_is_permissive() {
    let read = read_adapter(&adapter("    - op: unmount_surface\n")).unwrap();

    assert_that!(read.strict).is_false();
    assert_that!(read.catalogs).is_empty();
}

#[test]
fn read_adapter_inline_catalog_not_a_mapping_is_an_error() {
    let text = concat!(
        "- name: c\n  action: render_surface\n  protocolVersion: '1.0'\n",
        "  catalogPaths: []\n  catalogs: [basic]\n  steps: [{op: unmount_surface}]\n",
    );
    let case = parse_suite(ADAPTER_SUITE, text).unwrap().remove(0);

    let error = read_adapter(&case).unwrap_err();

    assert_that!(error).contains("inline catalog \"basic\" is not a mapping");
}

#[test]
fn read_adapter_without_protocol_version_is_an_error() {
    let text = "- name: c\n  action: render_surface\n  catalogPaths: []\n  steps: [{op: unmount_surface}]\n";
    let case = parse_suite(ADAPTER_SUITE, text).unwrap().remove(0);

    let error = read_adapter(&case).unwrap_err();

    assert_that!(error).contains("`protocolVersion` is missing");
}

#[test]
fn read_adapter_without_steps_is_an_error() {
    let text =
        "- name: c\n  action: render_surface\n  protocolVersion: '1.0'\n  catalogPaths: []\n";
    let case = parse_suite(ADAPTER_SUITE, text).unwrap().remove(0);

    let error = read_adapter(&case).unwrap_err();

    assert_that!(error).contains("`steps` is missing");
}

#[test]
fn read_adapter_empty_steps_is_an_error() {
    let text = "- name: c\n  action: render_surface\n  protocolVersion: '1.0'\n  catalogPaths: []\n  steps: []\n";
    let case = parse_suite(ADAPTER_SUITE, text).unwrap().remove(0);

    let error = read_adapter(&case).unwrap_err();

    assert_that!(error).contains("`steps` is empty");
}

#[test]
fn read_accessibility_reads_the_setup() {
    let read = read_accessibility(&a11y("    axeCore: []\n")).unwrap();

    assert_that!(read.protocol_version).is_equal_to("1.0".to_owned());
    assert_that!(read.catalog_path).is_equal_to("catalogs/basic/v1/catalog.json".to_owned());
}

#[test]
fn read_accessibility_empty_steps_is_an_error() {
    let text = concat!(
        "- name: c\n  action: accessibility_check\n  protocolVersion: '1.0'\n",
        "  catalogPath: x.json\n  messages: []\n  assertions: {axeCore: []}\n  steps: []\n",
    );
    let case = parse_suite(ACCESSIBILITY_SUITE, text).unwrap().remove(0);

    let error = read_accessibility(&case).unwrap_err();

    assert_that!(error).contains("`steps` is empty");
}
