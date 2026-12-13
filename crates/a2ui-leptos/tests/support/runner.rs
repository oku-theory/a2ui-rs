//! The vendored suites, the run list, and the strict reader of each case into the ops and
//! assertions the browser runner executes.

use a2ui_conformance::{Case, assert_case_keys, assert_known_keys, parse_suite};
use serde_json::{Map, Value};

pub use super::a11y::AxeRule;
use super::view_tree::ViewTree;

/// The framework adapter suite, relative to `conformance/`.
pub const ADAPTER_SUITE: &str = "core/adapter_conformance.yaml";
/// The accessibility suite, relative to `conformance/`.
pub const ACCESSIBILITY_SUITE: &str = "core/accessibility.yaml";

const ADAPTER_TEXT: &str =
    include_str!("../../../../vendor/a2ui/conformance/core/adapter_conformance.yaml");
const ACCESSIBILITY_TEXT: &str =
    include_str!("../../../../vendor/a2ui/conformance/core/accessibility.yaml");

/// The cases the browser runner executes; every other case is named in `skips.toml`.
pub const RUN: &[&str] = &[
    "single_message_v10_surface_render",
    "progressive_arrival_placeholder_upgrade_in_place",
    "dynamic_repeater_list_insert_delete_reorder_and_index",
    "two_way_binding_control_write_updates_dependents",
    "two_way_binding_inputs_checkbox_choice_slider_datetime",
    "type_change_under_same_id_resets_view_state",
    "divider_and_slider_datetime_render",
    "multi_catalog_mixed_surface_rendering",
    "teardown_unmount_releases_subscriptions",
    "delete_surface_unmounts_view",
    "removed_components_release_subscriptions",
    "test_accessibility_live_region_assertive",
    "tree_hierarchy_declared_order",
    "action_execution_event_vs_local_function_call",
    "user_activation_gated_function_gesture_vs_programmatic",
    "accessibility_attributes_and_implicit_label_override",
    "agent_function_action_failure_reports_expression_error",
    "test_accessibility_attributes_plumbing",
    "test_accessibility_implicit_label_inference",
    "test_accessibility_interactive_roles_and_states",
    "test_accessibility_dynamic_label_and_hidden_binding",
    "tabs_switch_content",
    "modal_open_shows_content",
    "media_components_bind_url_and_name",
    "test_accessibility_hidden_subtree",
    "validation_results_error_disables_warning_allows",
];

/// The adapter suite's cases.
pub fn adapter_cases() -> Result<Vec<Case>, String> {
    parse_suite(ADAPTER_SUITE, ADAPTER_TEXT)
}

/// The accessibility suite's cases.
pub fn accessibility_cases() -> Result<Vec<Case>, String> {
    parse_suite(ACCESSIBILITY_SUITE, ACCESSIBILITY_TEXT)
}

/// What a step does before its assertions are checked.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Feed `messages` to the processor, mounting the surface view when it is not yet mounted.
    ProcessMessages { messages: Vec<Value> },
    /// Write `value` through the rendered control of the node `target`.
    UserInput { target: String, value: Value },
    /// Trigger `target` as a click or tap does; with user activation unless the step says not.
    UserGesture { target: String, activation: bool },
    /// Trigger `target`'s action from code; without user activation unless the step says so.
    ProgrammaticInvoke { target: String, activation: bool },
    /// Unmount and dispose the rendered surface view.
    UnmountSurface,
}

/// One assertion a step checks after its op settles.
#[derive(Debug, Clone, PartialEq)]
pub enum Expect {
    ViewTree(ViewTree),
    DataModel(Value),
    Actions(Vec<Value>),
    Errors(Vec<Value>),
    Outbound(Vec<Value>),
    ThemeAbsent,
    AccessibilityTree(Map<String, Value>),
    SameViewIdentity(Vec<String>),
    NewViewIdentity(Vec<String>),
    DisposedNodes(Vec<String>),
    SurfaceRemoved,
    ActiveSubscriptions(u64),
}

/// An adapter case: the processor setup it names, then its steps.
#[derive(Debug, Clone, PartialEq)]
pub struct AdapterCase {
    /// The protocol version its messages speak.
    pub protocol_version: String,
    /// Catalog files, relative to `conformance/`, registered before the first step.
    pub catalog_paths: Vec<String>,
    /// Inline catalogs registered beside them, such as a custom component's.
    pub catalogs: Vec<Map<String, Value>>,
    /// Whether the processor runs strict. `strictMode` absent means permissive, since a renderer
    /// renders a stream progressively: a reference may arrive after its parent.
    pub strict: bool,
    pub steps: Vec<Step>,
}

/// One step of an adapter case.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub op: Op,
    pub expects: Vec<Expect>,
}

const ADAPTER_CASE_KEYS: [&str; 5] = [
    "protocolVersion",
    "catalogPaths",
    "catalogs",
    "strictMode",
    "steps",
];

const EXPECT_KEYS: [&str; 12] = [
    "expectViewTree",
    "expectDataModel",
    "expectActions",
    "expectErrors",
    "expectOutbound",
    "expectThemeAbsent",
    "expectAccessibilityTree",
    "expectSameViewIdentity",
    "expectNewViewIdentity",
    "expectDisposedNodes",
    "expectSurfaceRemoved",
    "expectActiveSubscriptions",
];

/// An adapter case, read strictly: every key is read, and an unknown key, op or assertion is
/// an error, never ignored.
pub fn read_adapter(case: &Case) -> Result<AdapterCase, String> {
    let at = case.at();
    assert_case_keys(case, &ADAPTER_CASE_KEYS)?;
    let fields = &case.body;
    let catalog_paths = list(fields, "catalogPaths", &at)?
        .iter()
        .map(|path| {
            path.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{at}: catalog path {path} is not a string"))
        })
        .collect::<Result<_, _>>()?;
    let catalogs = match fields.get("catalogs") {
        None => Vec::new(),
        Some(_) => list(fields, "catalogs", &at)?
            .into_iter()
            .map(|catalog| match catalog {
                Value::Object(catalog) => Ok(catalog),
                other => Err(format!("{at}: inline catalog {other} is not a mapping")),
            })
            .collect::<Result<_, _>>()?,
    };
    let steps = list(fields, "steps", &at)?
        .iter()
        .enumerate()
        .map(|(index, item)| step(item, &format!("{at}#steps/{index}")))
        .collect::<Result<Vec<_>, _>>()?;
    if steps.is_empty() {
        return Err(format!(
            "{at}: `steps` is empty, so the case asserts nothing"
        ));
    }
    Ok(AdapterCase {
        protocol_version: string(fields, "protocolVersion", &at)?,
        catalog_paths,
        catalogs,
        strict: flag(fields, "strictMode", &at)?.unwrap_or(false),
        steps,
    })
}

fn step(value: &Value, at: &str) -> Result<Step, String> {
    let Value::Object(fields) = value else {
        return Err(format!("{at}: a step is a mapping"));
    };
    let (op, op_keys): (Op, &[&str]) = match string(fields, "op", at)?.as_str() {
        "process_messages" => (
            Op::ProcessMessages {
                messages: list(fields, "messages", at)?,
            },
            &["messages"],
        ),
        "user_input" => (
            Op::UserInput {
                target: string(fields, "targetNode", at)?,
                value: fields
                    .get("inputValue")
                    .cloned()
                    .ok_or_else(|| format!("{at}: `user_input` needs an `inputValue`"))?,
            },
            &["targetNode", "inputValue"],
        ),
        "user_gesture" => (
            Op::UserGesture {
                target: string(fields, "targetNode", at)?,
                activation: flag(fields, "userActivation", at)?.unwrap_or(true),
            },
            &["targetNode", "userActivation"],
        ),
        "programmatic_invoke" => (
            Op::ProgrammaticInvoke {
                target: string(fields, "targetNode", at)?,
                activation: flag(fields, "userActivation", at)?.unwrap_or(false),
            },
            &["targetNode", "userActivation"],
        ),
        "unmount_surface" => (Op::UnmountSurface, &[]),
        other => return Err(format!("{at}: unknown op `{other}`")),
    };
    let allowed: Vec<&str> = ["op"]
        .iter()
        .chain(op_keys)
        .chain(&EXPECT_KEYS)
        .copied()
        .collect();
    assert_known_keys(fields, &allowed, at)?;
    let expects = EXPECT_KEYS
        .iter()
        .filter_map(|key| fields.get(*key).map(|value| expect(key, value, at)))
        .collect::<Result<_, _>>()?;
    Ok(Step { op, expects })
}

fn expect(key: &str, value: &Value, at: &str) -> Result<Expect, String> {
    let at = format!("{at}#{key}");
    let names = || -> Result<Vec<String>, String> {
        let Value::Array(items) = value else {
            return Err(format!("{at}: not a list"));
        };
        items
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{at}: {item} is not a string"))
            })
            .collect()
    };
    let items = || match value {
        Value::Array(items) => Ok(items.clone()),
        other => Err(format!("{at}: {other} is not a list")),
    };
    let only_true = |made: Expect| match value {
        Value::Bool(true) => Ok(made),
        other => Err(format!(
            "{at}: {other} asserts nothing; only `true` is meaningful"
        )),
    };
    match key {
        "expectViewTree" => ViewTree::parse(value, &at).map(Expect::ViewTree),
        "expectDataModel" => Ok(Expect::DataModel(value.clone())),
        "expectActions" => items().map(Expect::Actions),
        "expectErrors" => items().map(Expect::Errors),
        "expectOutbound" => items().map(Expect::Outbound),
        "expectThemeAbsent" => only_true(Expect::ThemeAbsent),
        "expectAccessibilityTree" => match value {
            Value::Object(nodes) => Ok(Expect::AccessibilityTree(nodes.clone())),
            other => Err(format!("{at}: {other} is not a mapping")),
        },
        "expectSameViewIdentity" => names().map(Expect::SameViewIdentity),
        "expectNewViewIdentity" => names().map(Expect::NewViewIdentity),
        "expectDisposedNodes" => names().map(Expect::DisposedNodes),
        "expectSurfaceRemoved" => only_true(Expect::SurfaceRemoved),
        "expectActiveSubscriptions" => value
            .as_u64()
            .map(Expect::ActiveSubscriptions)
            .ok_or_else(|| format!("{at}: {value} is not a count")),
        other => Err(format!("{at}: unknown assertion `{other}`")),
    }
}

/// An accessibility case: the processor setup it names, then its mount-and-check steps.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessibilityCase {
    /// The protocol version its messages speak.
    pub protocol_version: String,
    /// The catalog file, relative to `conformance/`, registered before the first step.
    pub catalog_path: String,
    pub steps: Vec<AccessibilityStep>,
}

/// One mount-and-check of an accessibility case: the messages it processes and what it asserts.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessibilityStep {
    pub messages: Vec<Value>,
    pub rules: Vec<AxeRule>,
    pub tree: Map<String, Value>,
}

const ACCESSIBILITY_CASE_KEYS: [&str; 6] = [
    "protocolVersion",
    "catalogPath",
    "messages",
    "steps",
    "surface",
    "assertions",
];

/// An accessibility case, read strictly: its steps are its `steps` when it has them, else one
/// step of its top-level `messages` and `assertions`.
///
/// The surface is built from messages, the protocol path; `surface` restates it for renderers
/// that take a surface directly, so it is accepted and not read. A case with `steps` restates
/// its first surface at the top level with unresolved bindings in `assertions`, for headless
/// runtimes; that block is read (its axe rules must be the four) but not run.
pub fn read_accessibility(case: &Case) -> Result<AccessibilityCase, String> {
    let at = case.at();
    assert_case_keys(case, &ACCESSIBILITY_CASE_KEYS)?;
    let top = accessibility_step(&case.body, &at)?;
    let steps = match case.get("steps") {
        None => vec![top],
        Some(_) => accessibility_steps(&case.body, &at)?,
    };
    Ok(AccessibilityCase {
        protocol_version: string(&case.body, "protocolVersion", &at)?,
        catalog_path: string(&case.body, "catalogPath", &at)?,
        steps,
    })
}

fn accessibility_steps(
    fields: &Map<String, Value>,
    at: &str,
) -> Result<Vec<AccessibilityStep>, String> {
    let items = list(fields, "steps", at)?;
    if items.is_empty() {
        return Err(format!(
            "{at}: `steps` is empty, so the case asserts nothing"
        ));
    }
    items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let at = format!("{at}#steps/{index}");
            let Value::Object(fields) = item else {
                return Err(format!("{at}: a step is a mapping"));
            };
            assert_known_keys(fields, &["messages", "assertions"], &at)?;
            accessibility_step(fields, &at)
        })
        .collect()
}

fn accessibility_step(fields: &Map<String, Value>, at: &str) -> Result<AccessibilityStep, String> {
    let messages = list(fields, "messages", at)?;
    let Some(Value::Object(assertions)) = fields.get("assertions") else {
        return Err(format!("{at}: `assertions` is not a mapping"));
    };
    let at = format!("{at}#assertions");
    assert_known_keys(assertions, &["axeCore", "accessibilityTree"], &at)?;
    let rules = list(assertions, "axeCore", &at)?
        .iter()
        .map(|rule| {
            rule.as_str()
                .ok_or_else(|| format!("{at}: axe rule {rule} is not a string"))
                .and_then(|id| AxeRule::parse(id).map_err(|error| format!("{at}: {error}")))
        })
        .collect::<Result<_, _>>()?;
    let tree = match assertions.get("accessibilityTree") {
        Some(Value::Object(nodes)) => nodes.clone(),
        None => Map::new(),
        Some(other) => {
            return Err(format!(
                "{at}: `accessibilityTree` is {other}, not a mapping"
            ));
        }
    };
    Ok(AccessibilityStep {
        messages,
        rules,
        tree,
    })
}

fn string(fields: &Map<String, Value>, key: &str, at: &str) -> Result<String, String> {
    match fields.get(key) {
        Some(Value::String(text)) => Ok(text.clone()),
        Some(other) => Err(format!("{at}: `{key}` is {other}, not a string")),
        None => Err(format!("{at}: `{key}` is missing")),
    }
}

fn list(fields: &Map<String, Value>, key: &str, at: &str) -> Result<Vec<Value>, String> {
    match fields.get(key) {
        Some(Value::Array(items)) => Ok(items.clone()),
        Some(other) => Err(format!("{at}: `{key}` is {other}, not a list")),
        None => Err(format!("{at}: `{key}` is missing")),
    }
}

fn flag(fields: &Map<String, Value>, key: &str, at: &str) -> Result<Option<bool>, String> {
    match fields.get(key) {
        None => Ok(None),
        Some(Value::Bool(flag)) => Ok(Some(*flag)),
        Some(other) => Err(format!("{at}: `{key}` is {other}, not a bool")),
    }
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
#[path = "runner_tests.rs"]
mod runner_tests;
