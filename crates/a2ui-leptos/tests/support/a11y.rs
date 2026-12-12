//! The accessibility checker: the four axe-core rules `accessibility.yaml` names, in Rust, over a
//! `DomSnapshot`.
//!
//! The rules follow axe-core 4's: `button-name`, `aria-valid-attr-value`, `aria-allowed-attr` and
//! `aria-hidden-focus`. The first three skip an element under the `hidden` attribute, which no one
//! perceives; `aria-hidden="true"` content is still checked, as axe does. Departures, all
//! stricter: an unknown `aria-*` attribute fails `aria-valid-attr-value` (axe reports it under
//! `aria-valid-attr`, which the suite does not name); every id an `IDREFS` attribute names must
//! exist, and exist once (axe asks only one to exist); `button-name` also checks `role="button"`
//! elements; and only `inert` takes a subtree out of focus for `aria-hidden-focus`, since the
//! `hidden` attribute can lose to author CSS the checker cannot see (decision 144 sets `inert`).
//! Nothing here reads CSS: colour contrast, landmarks and heading order are not checked (the crate
//! README says so).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::aria;

/// One of the four axe-core rules the accessibility suite names, checked in Rust.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxeRule {
    /// `button-name`: a button has an accessible name.
    ButtonName,
    /// `aria-valid-attr-value`: every `aria-*` attribute exists and has a valid value.
    AriaValidAttrValue,
    /// `aria-allowed-attr`: every `aria-*` attribute is allowed on the element's role.
    AriaAllowedAttr,
    /// `aria-hidden-focus`: nothing under `aria-hidden="true"` takes focus.
    AriaHiddenFocus,
}

impl AxeRule {
    /// The rule axe-core names `id`; any other id is an error.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "the suite reader that parses rule ids runs natively"
        )
    )]
    pub fn parse(id: &str) -> Result<Self, String> {
        match id {
            "button-name" => Ok(Self::ButtonName),
            "aria-valid-attr-value" => Ok(Self::AriaValidAttrValue),
            "aria-allowed-attr" => Ok(Self::AriaAllowedAttr),
            "aria-hidden-focus" => Ok(Self::AriaHiddenFocus),
            other => Err(format!("axe rule `{other}` has no Rust checker")),
        }
    }

    /// The id axe-core gives the rule.
    pub fn id(self) -> &'static str {
        match self {
            Self::ButtonName => "button-name",
            Self::AriaValidAttrValue => "aria-valid-attr-value",
            Self::AriaAllowedAttr => "aria-allowed-attr",
            Self::AriaHiddenFocus => "aria-hidden-focus",
        }
    }
}

/// An element as the checker sees it: tag, attributes, its own text and its child elements.
///
/// Built from the rendered DOM in the browser (`dom_snapshot::snapshot`) or by hand natively.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DomSnapshot {
    /// The lowercase tag name.
    pub tag: String,
    /// Its attributes, name to value; a boolean attribute has an empty value.
    pub attributes: BTreeMap<String, String>,
    /// The text of its direct text nodes, joined.
    pub text: String,
    /// Its child elements, in document order.
    pub children: Vec<DomSnapshot>,
}

impl DomSnapshot {
    /// An element `tag` with no attribute, text or child.
    pub fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_owned(),
            ..Self::default()
        }
    }

    /// The element with attribute `name` set to `value`.
    #[must_use]
    pub fn attr(mut self, name: &str, value: &str) -> Self {
        self.attributes.insert(name.to_owned(), value.to_owned());
        self
    }

    /// The element with its own text set to `text`.
    #[must_use]
    pub fn text(mut self, text: &str) -> Self {
        text.clone_into(&mut self.text);
        self
    }

    /// The element with `child` appended.
    #[must_use]
    pub fn child(mut self, child: Self) -> Self {
        self.children.push(child);
        self
    }

    fn has(&self, name: &str) -> bool {
        self.attributes.contains_key(name)
    }

    fn is(&self, name: &str, value: &str) -> bool {
        self.attributes.get(name).is_some_and(|have| have == value)
    }

    /// The name its content gives it: its text, and for each descendant not hidden from
    /// assistive technology, that descendant's `aria-label`, an `img`'s `alt`, or its content.
    fn content_text(&self) -> String {
        let mut text = self.text.clone();
        for child in self.children.iter().filter(|child| !child.hides()) {
            text.push_str(&child.own_name().unwrap_or_else(|| child.content_text()));
        }
        text
    }

    /// The name an element states for itself: a non-blank `aria-label`, or an `img`'s `alt`.
    fn own_name(&self) -> Option<String> {
        let label = self
            .attributes
            .get("aria-label")
            .filter(|l| !l.trim().is_empty());
        let alt = (self.tag == "img")
            .then(|| self.attributes.get("alt"))
            .flatten();
        label.or(alt).cloned()
    }

    /// Whether it hides itself and its subtree from assistive technology.
    fn hides(&self) -> bool {
        self.has("hidden") || self.is("aria-hidden", "true")
    }
}

/// A rule an element breaks: where, which rule, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The rule broken.
    pub rule: AxeRule,
    /// The element's address: tags and child indexes from the root, `body/div[0]/button[1]`.
    pub at: String,
    /// What is wrong, in a sentence.
    pub reason: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at {}: {}", self.rule.id(), self.at, self.reason)
    }
}

/// Every violation of `rules` in the tree under `root`; empty when it passes.
pub fn a11y_check(root: &DomSnapshot, rules: &[AxeRule]) -> Vec<Violation> {
    let mut seen = BTreeMap::new();
    collect_ids(root, &mut seen);
    let ids = seen
        .into_iter()
        .filter_map(|(id, count)| (count == 1).then_some(id))
        .collect();
    let page = Page { root, ids };
    let mut out = Vec::new();
    page.walk(root, &root.tag, Context::default(), rules, &mut out);
    out
}

/// What a node inherits from its ancestors.
#[derive(Debug, Clone, Copy, Default)]
struct Context {
    /// An ancestor (or the node) has the `hidden` attribute: no one perceives the subtree.
    hidden: bool,
    /// An ancestor (or the node) has `aria-hidden="true"`.
    aria_hidden: bool,
    /// An ancestor (or the node) is `inert`, so nothing under it takes focus.
    inert: bool,
}

struct Page<'a> {
    root: &'a DomSnapshot,
    /// The ids that occur exactly once: the only ones a reference can name unambiguously.
    ids: BTreeSet<String>,
}

impl Page<'_> {
    fn walk(
        &self,
        node: &DomSnapshot,
        at: &str,
        parent: Context,
        rules: &[AxeRule],
        out: &mut Vec<Violation>,
    ) {
        let context = Context {
            hidden: parent.hidden || node.has("hidden"),
            aria_hidden: parent.aria_hidden || node.is("aria-hidden", "true"),
            inert: parent.inert || node.has("inert"),
        };
        for &rule in rules {
            let reasons = match rule {
                AxeRule::ButtonName if !context.hidden => self.button_name(node),
                AxeRule::AriaValidAttrValue if !context.hidden => self.valid_values(node),
                AxeRule::AriaAllowedAttr if !context.hidden => allowed_attributes(node),
                AxeRule::AriaHiddenFocus => hidden_focus(node, context),
                _ => Vec::new(),
            };
            out.extend(reasons.into_iter().map(|reason| Violation {
                rule,
                at: at.to_owned(),
                reason,
            }));
        }
        for (index, child) in node.children.iter().enumerate() {
            let at = format!("{at}/{}[{index}]", child.tag);
            self.walk(child, &at, context, rules, out);
        }
    }

    /// `button-name`: a `<button>`, or an element whose role is `button`, has an accessible name.
    fn button_name(&self, node: &DomSnapshot) -> Vec<String> {
        let button = node.tag == "button"
            || aria::role(&node.tag, &node.attributes).as_deref() == Some("button");
        if !button || self.named(node) {
            return Vec::new();
        }
        vec!["a button with no accessible name".to_owned()]
    }

    /// Whether `node` has a name: `aria-label`, an `aria-labelledby` target's own name or content,
    /// an input button's `value`, `alt` or default label, its content, or `title`.
    fn named(&self, node: &DomSnapshot) -> bool {
        let blank = |text: &str| text.trim().is_empty();
        let label = node.attributes.get("aria-label").is_some_and(|l| !blank(l));
        let labelled_by = node.attributes.get("aria-labelledby").is_some_and(|refs| {
            refs.split_ascii_whitespace()
                .filter_map(|id| find(self.root, id))
                .any(|target| !blank(&target.own_name().unwrap_or_else(|| target.content_text())))
        });
        let input = node.tag == "input" && input_button_named(node);
        let title = node.attributes.get("title").is_some_and(|t| !blank(t));
        label || labelled_by || input || !blank(&node.content_text()) || title
    }

    /// `aria-valid-attr-value`: every `aria-*` attribute exists and has a valid value.
    fn valid_values(&self, node: &DomSnapshot) -> Vec<String> {
        aria_attributes(node)
            .filter_map(|(name, value)| match aria::attribute(name) {
                None => Some(format!("`{name}` is not an ARIA attribute")),
                // axe's exemption: a collapsed or unselected control's panel may be absent.
                Some(_) if name == "aria-controls" && controls_absent_panel(node) => {
                    (value.trim().is_empty()).then(|| format!("`{name}` is empty"))
                }
                Some(attribute) if !aria::valid_value(attribute.value, value, &self.ids) => {
                    Some(format!("`{name}=\"{value}\"` is not a valid value"))
                }
                Some(_) => None,
            })
            .collect()
    }
}

/// Whether an input button has a name of its own: `submit` and `reset` have a default label,
/// `button` needs a non-blank `value`, `image` a non-blank `alt`.
fn input_button_named(node: &DomSnapshot) -> bool {
    let non_blank = |name: &str| {
        node.attributes
            .get(name)
            .is_some_and(|value| !value.trim().is_empty())
    };
    let kind = node
        .attributes
        .get("type")
        .map(|kind| kind.to_ascii_lowercase());
    match kind.as_deref() {
        Some("submit" | "reset") => true,
        Some("button") => non_blank("value"),
        Some("image") => non_blank("alt"),
        _ => false,
    }
}

/// Whether `node` may name a panel that is not in the page: it is collapsed or unselected.
fn controls_absent_panel(node: &DomSnapshot) -> bool {
    node.is("aria-expanded", "false") || node.is("aria-selected", "false")
}

/// `aria-allowed-attr`: every `aria-*` attribute is allowed on the element's role.
fn allowed_attributes(node: &DomSnapshot) -> Vec<String> {
    let role = aria::role(&node.tag, &node.attributes);
    aria_attributes(node)
        .filter_map(|(name, _)| {
            let roles = aria::attribute(name)?.roles?;
            let allowed = role.as_deref().is_some_and(|role| roles.contains(&role));
            (!allowed).then(|| {
                let role = role.as_deref().unwrap_or("no role");
                format!("`{name}` is not allowed on {role}")
            })
        })
        .collect()
}

/// `aria-hidden-focus`: nothing under `aria-hidden="true"` takes focus.
fn hidden_focus(node: &DomSnapshot, context: Context) -> Vec<String> {
    if context.aria_hidden && !context.inert && focusable(node) {
        vec!["a focusable element inside aria-hidden=\"true\"".to_owned()]
    } else {
        Vec::new()
    }
}

/// Whether `node` is in the tab order: a native control not disabled, or a non-negative
/// `tabindex`, or `contenteditable`; a negative `tabindex` takes it out, and nothing puts a
/// disabled form control or a hidden input back in.
fn focusable(node: &DomSnapshot) -> bool {
    let form_control = matches!(
        node.tag.as_str(),
        "button" | "input" | "select" | "textarea"
    );
    if (form_control && node.has("disabled")) || (node.tag == "input" && node.is("type", "hidden"))
    {
        return false;
    }
    let tabindex = node
        .attributes
        .get("tabindex")
        .and_then(|index| index.trim().parse::<i64>().ok());
    if let Some(index) = tabindex {
        return index >= 0;
    }
    let native = match node.tag.as_str() {
        "a" | "area" => node.has("href"),
        "button" | "input" | "select" | "textarea" | "summary" | "iframe" => true,
        _ => false,
    };
    native
        || node
            .attributes
            .get("contenteditable")
            .is_some_and(|value| value.is_empty() || value == "true")
}

fn aria_attributes(node: &DomSnapshot) -> impl Iterator<Item = (&str, &str)> {
    node.attributes
        .iter()
        .filter(|(name, _)| name.starts_with("aria-"))
        .map(|(name, value)| (name.as_str(), value.as_str()))
}

/// Counts each id in the tree under `node`.
fn collect_ids(node: &DomSnapshot, ids: &mut BTreeMap<String, usize>) {
    if let Some(id) = node.attributes.get("id") {
        *ids.entry(id.clone()).or_default() += 1;
    }
    for child in &node.children {
        collect_ids(child, ids);
    }
}

fn find<'a>(node: &'a DomSnapshot, id: &str) -> Option<&'a DomSnapshot> {
    if node.is("id", id) {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "a11y_tests.rs"]
mod a11y_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "a11y_focus_tests.rs"]
mod a11y_focus_tests;
