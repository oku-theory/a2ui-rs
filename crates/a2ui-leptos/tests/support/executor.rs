//! The browser runner: each case's host and mounted surface, its ops, and its assertions read
//! back from the live DOM.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use a2ui_conformance::handlers::{bind_test_functions, test_catalog};
use a2ui_conformance::json_eq;
use a2ui_leptos::{Error, Host, NodeCtx, RendererRegistry, UnmountHandle};
use a2ui_runtime::{AgentMessage, Catalog, MessageLimits, Prop, ValidationRules};
use leptos::prelude::{ClassAttribute, ElementChild, IntoAny, document};
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, HtmlElement};
use serde_json::{Map, Value};

use super::a11y::a11y_check;
use super::controls::{checked, control_value, role, user_input};
use super::dom_snapshot::snapshot;
use super::effects::{Reports, actions, compare_actions, errors, outbound_eq, resolve_refs};
use super::runner::{AccessibilityCase, AdapterCase, Expect, Op};
use super::view_tree::{DomNode, NodeState, compare};

/// The one catalog file the suites name, relative to `conformance/`.
const BASIC: &str = "catalogs/basic/v1/catalog.json";

/// The catalog the suite names `path`; only the basic catalog is known.
fn catalog(path: &str, at: &str) -> Result<Catalog, String> {
    if path != BASIC {
        return Err(format!("{at}: unknown catalog file `{path}`"));
    }
    a2ui_catalog_basic::fresh_catalog().map_err(|error| format!("{at}: basic catalog: {error}"))
}

/// The basic renderers, and a `StatusBadge` for the custom catalog a case defines inline.
fn registry() -> RendererRegistry {
    RendererRegistry::basic().with("StatusBadge", |ctx: &NodeCtx| {
        let ctx = *ctx;
        Ok(leptos::html::span()
            .class("status-badge")
            .child(move || match ctx.prop("badgeText") {
                Some(
                    Prop::Plain(Value::String(text))
                    | Prop::Binding {
                        value: Value::String(text),
                        ..
                    },
                ) => text,
                _ => String::new(),
            })
            .into_any())
    })
}

/// A case's host, its mount point, and what it sent and reported.
struct Rig {
    host: Host,
    surface: String,
    parent: HtmlElement,
    handle: Option<UnmountHandle>,
    sent: Rc<RefCell<Vec<Value>>>,
    /// How many messages were sent before the running step.
    step_sent: Cell<usize>,
    reports: Rc<RefCell<Reports>>,
}

impl Rig {
    /// A host on `catalogs` with `rules`, its surface mounted in a fresh element of `<body>`.
    fn new(
        catalogs: Vec<Catalog>,
        rules: ValidationRules,
        messages: &[Value],
        at: &str,
    ) -> Result<Self, String> {
        // The basic catalog also declares the suite's test functions, which the host binds.
        let basic = a2ui_catalog_basic::CATALOG_ID;
        let catalogs = catalogs
            .into_iter()
            .map(|catalog| {
                if catalog.id() == basic {
                    test_catalog(at)
                } else {
                    Ok(catalog)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        // `Catalog` is not `Clone`: the binding gets a twin of the one the host holds.
        let bound = catalogs
            .iter()
            .any(|catalog| catalog.id() == basic)
            .then(|| test_catalog(at))
            .transpose()?;
        let model = data_model(messages);
        let mut catalogs = catalogs.into_iter();
        let first = catalogs
            .next()
            .ok_or_else(|| format!("{at}: the case names no catalog"))?;
        let sent = Rc::new(RefCell::new(Vec::new()));
        let reports = Rc::new(RefCell::new(Reports::default()));
        let (outbound, reported) = (Rc::clone(&sent), Rc::clone(&reports));
        let host = catalogs
            .fold(Host::builder(first), |builder, catalog| {
                builder.catalog(catalog)
            })
            .registry(registry())
            .rules(rules)
            .functions(move |registry| match bound {
                Some(catalog) => bind_test_functions(registry, &catalog, &model),
                None => Ok(()),
            })
            // A case's `openUrl` must not navigate the test page away.
            .url_opener(std::sync::Arc::new(a2ui_catalog_basic::NoOpener))
            .on_outbound(move |message| outbound.borrow_mut().push(message.to_json()))
            .on_error(move |error: &Error| reported.borrow_mut().record(error))
            .build()
            .map_err(|error| format!("{at}: host: {error}"))?;
        let surface = surface_id(messages)
            .ok_or_else(|| format!("{at}: no createSurface names the surface"))?;
        let parent = document()
            .create_element("div")
            .map_err(|_| format!("{at}: no element"))?
            .unchecked_into::<HtmlElement>();
        document()
            .body()
            .ok_or_else(|| format!("{at}: no body"))?
            .append_child(&parent)
            .map_err(|_| format!("{at}: cannot attach the mount"))?;
        let handle = host
            .mount_surface(&surface, &parent)
            .map_err(|error| format!("{at}: mount: {error}"))?;
        Ok(Self {
            host,
            surface,
            parent,
            handle: Some(handle),
            sent,
            step_sent: Cell::new(0),
            reports,
        })
    }

    /// Hands `messages` to the host, then lets the render effects run.
    async fn process(&self, messages: &[Value], at: &str) -> Result<(), String> {
        for message in messages {
            let message = resolve_refs(message, &self.sent.borrow(), at)?;
            let message = AgentMessage::from_json(&message, &MessageLimits::default())
                .map_err(|error| format!("{at}: message: {error}"))?;
            if let Err(error) = self.host.handle(message) {
                self.reports.borrow_mut().record(&error);
            }
        }
        leptos::task::tick().await;
        Ok(())
    }

    /// Starts step `at`: what it sends and reports from now on is its own.
    fn begin(&self, expects: &[Expect], at: &str) {
        self.step_sent.set(self.sent.borrow().len());
        let expected = expects
            .iter()
            .find_map(|expect| match expect {
                Expect::Errors(expected) => Some(expected.as_slice()),
                _ => None,
            })
            .unwrap_or_default();
        self.reports.borrow_mut().begin(expected, at);
    }

    /// The messages the running step sent.
    fn step_sent(&self) -> Vec<Value> {
        self.sent.borrow()[self.step_sent.get()..].to_vec()
    }

    /// Fires the action of the one node of component `target`, as code does.
    fn invoke(&self, target: &str, activation: bool, at: &str) -> Result<(), String> {
        let nodes = self.host.nodes(&self.surface, target);
        let [node] = nodes[..] else {
            return Err(format!("{at}: `{target}` stands for {} nodes", nodes.len()));
        };
        if let Err(error) = self
            .host
            .invoke_with(&self.surface, node, "action", None, activation)
        {
            self.reports.borrow_mut().record(&error);
        }
        Ok(())
    }

    /// The errors the running step reported and the mount's markup, to read a failure by.
    fn state(&self, at: &str) -> String {
        let reports = self.reports.borrow();
        let errors: Vec<&str> = reports
            .step()
            .iter()
            .map(|error| error.text.as_str())
            .collect();
        format!("{at}: errors {errors:?}; DOM {}", self.parent.outer_html())
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        drop(self.handle.take());
        self.parent.remove();
    }
}

/// The surface id of the first `createSurface` among `messages`.
fn surface_id(messages: &[Value]) -> Option<String> {
    messages.iter().find_map(|message| {
        message
            .get("createSurface")?
            .get("surfaceId")?
            .as_str()
            .map(str::to_owned)
    })
}

/// The data model the first `createSurface` among `messages` starts with, `{}` when none.
fn data_model(messages: &[Value]) -> Value {
    messages
        .iter()
        .find_map(|message| message.get("createSurface")?.get("dataModel").cloned())
        .unwrap_or_else(|| Value::Object(Map::new()))
}

/// Runs an adapter case; `Err` lists every op that failed and every assertion that disagreed.
pub async fn run_adapter(case: &AdapterCase, at: &str) -> Result<(), String> {
    let mut catalogs = case
        .catalog_paths
        .iter()
        .map(|path| catalog(path, at))
        .collect::<Result<Vec<_>, _>>()?;
    for inline in &case.catalogs {
        let document = Value::Object(inline.clone());
        catalogs.push(
            Catalog::from_json(&document, None, None)
                .map_err(|error| format!("{at}: inline catalog: {error}"))?,
        );
    }
    let rules = if case.strict {
        ValidationRules::strict()
    } else {
        ValidationRules::permissive()
    };
    let first: Vec<Value> = case
        .steps
        .iter()
        .flat_map(|step| match &step.op {
            Op::ProcessMessages { messages } => messages.clone(),
            _ => Vec::new(),
        })
        .collect();
    let mut rig = Rig::new(catalogs, rules, &first, at)?;
    let mut failures = Vec::new();
    for (index, step) in case.steps.iter().enumerate() {
        let at = format!("{at}#steps/{index}");
        let before = nodes(&rig.parent);
        rig.begin(&step.expects, &at);
        match &step.op {
            Op::ProcessMessages { messages } => rig.process(messages, &at).await?,
            Op::UnmountSurface => {
                drop(rig.handle.take());
                leptos::task::tick().await;
            }
            Op::UserInput { target, value } => {
                user_input(&before, target, value, &at)?;
                leptos::task::tick().await;
            }
            Op::UserGesture {
                target,
                activation: true,
            } => {
                click(&before, target, &at)?;
                leptos::task::tick().await;
            }
            Op::UserGesture { target, activation }
            | Op::ProgrammaticInvoke { target, activation } => {
                rig.invoke(target, *activation, &at)?;
                leptos::task::tick().await;
            }
        }
        let mut found = step
            .expects
            .iter()
            .map(|expect| check(&rig, expect, &before, &at))
            .collect::<Result<Vec<_>, _>>()?
            .concat();
        // A step that expects no errors reported none: an unexpected one fails it.
        if !step
            .expects
            .iter()
            .any(|expect| matches!(expect, Expect::Errors(_)))
        {
            found.extend(errors(rig.reports.borrow().step(), &[], &at));
        }
        if !found.is_empty() {
            failures.extend(found);
            failures.push(rig.state(&at));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

/// Every way the DOM disagrees with `expect` after a step; `Err` for an assertion not run yet.
fn check(
    rig: &Rig,
    expect: &Expect,
    before: &BTreeMap<String, Element>,
    at: &str,
) -> Result<Vec<String>, String> {
    let now = nodes(&rig.parent);
    let identity = |ids: &[String], same: bool| -> Vec<String> {
        ids.iter()
            .filter_map(|id| {
                let (Some(was), Some(is)) = (before.get(id), now.get(id)) else {
                    return Some(format!("{at}: `{id}` is not rendered before and after"));
                };
                (was.is_same_node(Some(is)) != same)
                    .then(|| format!("{at}: `{id}` same element is {}", !same))
            })
            .collect()
    };
    Ok(match expect {
        Expect::ViewTree(expected) => match rig.parent.query_selector("[data-node]") {
            Ok(Some(root)) => compare(expected, &dom_node(&root)?)
                .into_iter()
                .map(|mismatch| format!("{at}: {mismatch}"))
                .collect(),
            _ => vec![format!("{at}: nothing is rendered")],
        },
        Expect::DataModel(expected) => match rig.host.data_model(&rig.surface) {
            Some(model) if json_eq(&model, expected) => Vec::new(),
            other => vec![format!(
                "{at}: data model is {other:?}, expected {expected}"
            )],
        },
        Expect::Errors(expected) => errors(rig.reports.borrow().step(), expected, at),
        Expect::Actions(expected) => compare_actions(&actions(&rig.step_sent()), expected, at),
        Expect::Outbound(expected) => {
            let sent = rig.step_sent();
            if sent.len() == expected.len()
                && sent
                    .iter()
                    .zip(expected)
                    .all(|(have, want)| outbound_eq(have, want))
            {
                Vec::new()
            } else {
                vec![format!("{at}: sent {sent:?}, expected {expected:?}")]
            }
        }
        Expect::ThemeAbsent => theme(&rig.parent)
            .into_iter()
            .map(|found| format!("{at}: theme applied: {found}"))
            .collect(),
        Expect::AccessibilityTree(expected) => accessibility_tree(&rig.parent, expected, at),
        Expect::SameViewIdentity(ids) => identity(ids, true),
        Expect::NewViewIdentity(ids) => identity(ids, false),
        Expect::DisposedNodes(ids) => ids
            .iter()
            .filter(|id| before.get(*id).is_none_or(|element| element.is_connected()))
            .map(|id| format!("{at}: `{id}` was not rendered, or is still in the page"))
            .collect(),
        Expect::SurfaceRemoved => match rig.parent.query_selector("[data-node]") {
            Ok(None) => Vec::new(),
            _ => vec![format!("{at}: the surface still renders a node")],
        },
        Expect::ActiveSubscriptions(count) => {
            let live = rig.host.live_watchers();
            (u64::try_from(live).ok() != Some(*count))
                .then(|| format!("{at}: {live} live watchers, expected {count}"))
                .into_iter()
                .collect()
        }
    })
}

/// Clicks the element of node `target`, as a user's gesture does.
fn click(before: &BTreeMap<String, Element>, target: &str, at: &str) -> Result<(), String> {
    before
        .get(target)
        .and_then(|element| element.dyn_ref::<HtmlElement>())
        .ok_or_else(|| format!("{at}: `{target}` is not a rendered element"))?
        .click();
    Ok(())
}

/// The elements under `parent` carrying a node, by the ids a case names them with.
///
/// A component id names its one element; an id a template repeats names none, being ambiguous.
/// A path id, `root/children/1`, names the element at that place in the view tree; `root` is the
/// root's place, whatever its component id.
pub fn nodes(parent: &HtmlElement) -> BTreeMap<String, Element> {
    let mut named = BTreeMap::new();
    let mut repeated = Vec::new();
    if let Ok(list) = parent.query_selector_all("[data-node]") {
        for element in (0..list.length()).filter_map(|index| list.item(index)?.dyn_into().ok()) {
            let element: Element = element;
            let Some(id) = element.get_attribute("data-node") else {
                continue;
            };
            if named.insert(id.clone(), element).is_some() {
                repeated.push(id);
            }
        }
    }
    for id in repeated {
        named.remove(&id);
    }
    if let Ok(Some(root)) = parent.query_selector("[data-node]") {
        paths(&root, "root".to_owned(), &mut named);
    }
    named
}

/// `element` at `path`, and each node under it at its child path.
fn paths(element: &Element, path: String, out: &mut BTreeMap<String, Element>) {
    for (index, child) in node_children(element).iter().enumerate() {
        paths(child, format!("{path}/children/{index}"), out);
    }
    out.insert(path, element.clone());
}

/// The nodes `element` holds: its nearest descendants carrying a `data-node`.
fn node_children(element: &Element) -> Vec<Element> {
    let mut out = Vec::new();
    let list = element.children();
    for child in (0..list.length()).filter_map(|index| list.item(index)) {
        if child.has_attribute("data-node") {
            out.push(child);
        } else {
            out.extend(node_children(&child));
        }
    }
    out
}

/// The node `element` shows, and its child nodes: the nearest `data-node` descendants.
fn dom_node(element: &Element) -> Result<DomNode, String> {
    let kind = element.get_attribute("data-component");
    let mut rendered = Map::new();
    match kind.as_deref() {
        Some("Text") => {
            rendered.insert("text".to_owned(), element.text_content().into());
        }
        Some("StatusBadge") => {
            rendered.insert("badgeText".to_owned(), element.text_content().into());
        }
        Some("Divider") => {
            rendered.insert("axis".to_owned(), element.get_attribute("data-axis").into());
        }
        Some("TextField" | "Slider" | "DateTimeInput" | "CheckBox" | "ChoicePicker") => {
            rendered.insert("value".to_owned(), control_value(element));
        }
        Some("Image" | "Video" | "AudioPlayer") => {
            let media = element
                .query_selector("img, video, audio")
                .ok()
                .flatten()
                .and_then(|media| media.get_attribute("src"));
            rendered.insert("url".to_owned(), media.into());
        }
        Some("Icon") => {
            let glyph = element
                .query_selector("svg")
                .ok()
                .flatten()
                .and_then(|svg| svg.get_attribute("data-icon"));
            rendered.insert("name".to_owned(), glyph.into());
        }
        _ => {}
    }
    rendered.extend(checks(element));
    let state = element.get_attribute("data-state").unwrap_or_default();
    let children = node_children(element)
        .iter()
        .map(dom_node)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(DomNode {
        id: element.get_attribute("data-node").unwrap_or_default(),
        kind,
        state: NodeState::parse(&state)?,
        occupies_layout: element.get_client_rects().length() > 0,
        rendered,
        children,
    })
}

/// What node `element` shows of its checks, as an assistive technology finds it.
///
/// `isValid` is false while the node or its control carries `aria-invalid`. The messages are the
/// `.a2ui-check` elements of the region an `aria-describedby` names: each failed check, in order,
/// the errors among them as `validationErrors` and the others' messages as `hints`.
pub fn checks(element: &Element) -> Map<String, Value> {
    let invalid = !own(element, "[aria-invalid='true']").is_empty();
    let described: Vec<String> = own(element, "[aria-describedby]")
        .iter()
        .filter_map(|inner| inner.get_attribute("aria-describedby"))
        .collect();
    let region = described
        .iter()
        .flat_map(|ids| ids.split_whitespace())
        .filter_map(|id| document().get_element_by_id(id))
        .find(|named| named.class_list().contains("a2ui-checks"));
    let mut results = Vec::new();
    let (mut errors, mut hints) = (Vec::new(), Vec::new());
    if let Some(region) = region
        && let Ok(list) = region.query_selector_all(".a2ui-check")
    {
        for check in
            (0..list.length()).filter_map(|index| list.item(index)?.dyn_into::<Element>().ok())
        {
            let severity = check.get_attribute("data-severity").unwrap_or_default();
            let message = check.text_content().unwrap_or_default();
            let mut result = Map::new();
            result.insert("valid".to_owned(), false.into());
            if let Some(code) = check.get_attribute("data-code") {
                result.insert("code".to_owned(), code.into());
            }
            if !message.is_empty() {
                result.insert("message".to_owned(), message.clone().into());
                if severity == "error" {
                    errors.push(Value::from(message));
                } else {
                    hints.push(Value::from(message));
                }
            }
            result.insert("severity".to_owned(), severity.into());
            results.push(Value::Object(result));
        }
    }
    let mut shown = Map::new();
    shown.insert("isValid".to_owned(), (!invalid).into());
    shown.insert("validationErrors".to_owned(), errors.into());
    shown.insert("validationResults".to_owned(), results.into());
    shown.insert("hints".to_owned(), hints.into());
    shown
}

/// `element` and its descendants matching `selector` that belong to its node, not a child node's.
fn own(element: &Element, selector: &str) -> Vec<Element> {
    let mut found: Vec<Element> = element
        .matches(selector)
        .unwrap_or(false)
        .then(|| element.clone())
        .into_iter()
        .collect();
    if let Ok(list) = element.query_selector_all(selector) {
        found.extend(
            (0..list.length())
                .filter_map(|index| list.item(index)?.dyn_into::<Element>().ok())
                .filter(|inner| {
                    inner
                        .closest("[data-node]")
                        .ok()
                        .flatten()
                        .is_some_and(|node| node.is_same_node(Some(element)))
                }),
        );
    }
    found
}

/// What under `parent` carries a theme: a style on the surface, or a `<style>` element.
fn theme(parent: &HtmlElement) -> Vec<String> {
    let mut found = Vec::new();
    if let Ok(Some(surface)) = parent.query_selector(".a2ui-surface")
        && let Some(style) = surface.get_attribute("style")
    {
        found.push(format!("surface style `{style}`"));
    }
    if let Ok(Some(_)) = parent.query_selector("style") {
        found.push("a <style> element".to_owned());
    }
    found
}

/// Every way the accessibility attributes under `parent` disagree with `expected`.
fn accessibility_tree(
    parent: &HtmlElement,
    expected: &Map<String, Value>,
    at: &str,
) -> Vec<String> {
    let mut found = Vec::new();
    for (id, fields) in expected {
        let Ok(Some(element)) = parent.query_selector(&format!("[data-node='{id}']")) else {
            found.push(format!("{at}: `{id}` is not rendered"));
            continue;
        };
        let Value::Object(fields) = fields else {
            found.push(format!("{at}: `{id}` expects {fields}, not a mapping"));
            continue;
        };
        for (key, want) in fields {
            let have: Value = match key.as_str() {
                "label" => name(&element).into(),
                "live" => element.get_attribute("aria-live").into(),
                "hidden" => element.has_attribute("hidden").into(),
                "role" => role(&element).into(),
                "checked" => checked(&element).into(),
                "description" => element
                    .get_attribute("aria-describedby")
                    .and_then(|id| document().get_element_by_id(&id))
                    .and_then(|described| described.text_content())
                    .into(),
                other => {
                    found.push(format!("{at}: `{id}`: unknown accessibility key `{other}`"));
                    continue;
                }
            };
            if !json_eq(&have, want) {
                found.push(format!("{at}: `{id}` {key} is {have}, expected {want}"));
            }
        }
    }
    found
}

/// The name node `element` carries: its `aria-label`, else the text of its `aria-labelledby`.
fn name(element: &Element) -> Option<String> {
    element.get_attribute("aria-label").or_else(|| {
        let ids = element.get_attribute("aria-labelledby")?;
        let texts: Vec<String> = ids
            .split_whitespace()
            .filter_map(|id| document().get_element_by_id(id)?.text_content())
            .collect();
        Some(texts.join(" "))
    })
}

/// Runs an accessibility case: each step's messages, then its axe rules and tree on the DOM.
pub async fn run_accessibility(case: &AccessibilityCase, at: &str) -> Result<(), String> {
    let catalogs = vec![catalog(&case.catalog_path, at)?];
    let first: Vec<Value> = case
        .steps
        .iter()
        .flat_map(|step| step.messages.clone())
        .collect();
    let rig = Rig::new(catalogs, ValidationRules::strict(), &first, at)?;
    let mut failures = Vec::new();
    for (index, step) in case.steps.iter().enumerate() {
        let at = format!("{at}#steps/{index}");
        rig.process(&step.messages, &at).await?;
        failures.extend(
            a11y_check(&snapshot(&rig.parent), &step.rules)
                .into_iter()
                .map(|violation| format!("{at}: {violation:?}")),
        );
        failures.extend(accessibility_tree(&rig.parent, &step.tree, &at));
        // A refused message or a fallback can leave a DOM the rules pass on: no error is expected.
        failures.extend(
            rig.reports
                .borrow_mut()
                .drain()
                .into_iter()
                .map(|error| format!("{at}: unexpected error: {}", error.text)),
        );
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}
