//! Builds the tree of a surface: expands children from `root` and reads each node's props.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::delta::{Delta, Reads};
use super::{CheckResult, Node, NodeId, NodeIds, NodeState, NodeTree, Prop, Validation};
use crate::catalog::{CatalogSet, DynType, PropKind, PropSpec, SlotStep};
use crate::coerce;
use crate::context::resolve_path;
use crate::error::{Error, ProcessFailure};
use crate::keys::PATH_KEY;
use crate::pointer::Pointer;
use crate::processor::{Resolved, ScopeSpec, component_catalog, state_limit};
use crate::surface::{Surface, View, unescape_deep};

/// The component definitions a refresh reads, stored or as a staged message would leave them.
pub(crate) trait Components {
    /// The component `id`, if there is one.
    fn component(&self, id: &str) -> Option<&Map<String, Value>>;
}

impl Components for Surface {
    fn component(&self, id: &str) -> Option<&Map<String, Value>> {
        Surface::component(self, id)
    }
}

impl Components for View<'_> {
    fn component(&self, id: &str) -> Option<&Map<String, Value>> {
        self.get(id)
    }
}

/// What a tree is refreshed from.
pub(crate) struct Inputs<'a> {
    /// The surface, which the processor may not hold yet; its data model is the one to read.
    pub(crate) surface: &'a Surface,
    /// The components as the surface will hold them.
    pub(crate) components: &'a dyn Components,
    /// The catalogs its components are looked up in.
    pub(crate) catalogs: &'a CatalogSet,
    /// The most nodes the tree may hold.
    pub(crate) max_nodes: usize,
}

/// The children of the node being refreshed that a new child may be matched to.
#[derive(Default)]
pub(super) struct Matching {
    /// The old children, by component id, data path and occurrence among its siblings.
    pub(super) pool: BTreeMap<(String, Pointer, usize), NodeId>,
    /// How many children of each component id and data path the new props named so far.
    pub(super) seen: BTreeMap<(String, Pointer), usize>,
}

pub(super) struct Builder<'a, E> {
    pub(super) inputs: &'a Inputs<'a>,
    pub(super) ids: &'a mut NodeIds,
    pub(super) eval: E,
    /// The tree being refreshed, as it stands.
    pub(super) base: &'a NodeTree,
    /// The nodes made so far, finished or not.
    pub(super) made: usize,
    /// The components reported as of an unknown type, each reported once.
    pub(super) reported: BTreeSet<String>,
    pub(super) delta: Delta,
    pub(super) matching: Matching,
}

impl<E> Builder<'_, E>
where
    E: FnMut(&Value, ScopeSpec) -> Resolved,
{
    /// The node of component `id` and, beneath it, the nodes of its children.
    ///
    /// The recursion is as deep as the surface's topology allows, which its checks bound: a
    /// cycle, a self reference or a component too deep never reaches a build.
    pub(super) fn expand(
        &mut self,
        id: &str,
        data_path: &Pointer,
        items: &[usize],
    ) -> Result<NodeId, Error> {
        let max = self.inputs.max_nodes;
        if self.made >= max {
            return Err(state_limit("Node", max));
        }
        self.made += 1;
        let node_id = self.ids.next();
        self.delta.created.push(node_id);
        let mut node = Node {
            id: node_id,
            component_id: id.to_owned(),
            instance_id: instance_id(id, items),
            kind: None,
            state: NodeState::Pending,
            data_path: data_path.clone(),
            props: Vec::new(),
            metadata: None,
            accessibility: None,
            validation: None,
            items: items.to_vec(),
        };
        let mut reads = Reads::default();
        // The id is held before its children, so they number after it.
        if let Some(component) = self.inputs.components.component(id) {
            // A new node's children are all new: the old ones are matched to the node refreshed.
            let outer = std::mem::take(&mut self.matching);
            let filled = self.fill(&mut node, component);
            self.matching = outer;
            reads = filled?;
        }
        self.delta.held.push((node, reads));
        Ok(node_id)
    }

    /// Whether the unknown type `kind` of component `id` is reported now.
    ///
    /// It is when neither this refresh nor a node the tree holds already stands for `id` as an
    /// unknown type: a template growing, or a component sent again, reports nothing new.
    fn first_unknown(&mut self, id: &str, kind: Option<&str>) -> bool {
        let held = self.base.of_component(id).any(|node| {
            !self.delta.destroyed.contains(&node)
                && self.base.node(node).is_some_and(|held| {
                    held.state == NodeState::UnknownType && held.kind.as_deref() == kind
                })
        });
        !held && self.reported.insert(id.to_owned())
    }

    /// Gives `node` the type and props of `component`.
    pub(super) fn fill(
        &mut self,
        node: &mut Node,
        component: &Map<String, Value>,
    ) -> Result<Reads, Error> {
        let surface = self.inputs.surface;
        let catalog = component_catalog(
            component,
            &node.component_id,
            surface.id(),
            surface.catalog_id(),
            self.inputs.catalogs,
        )?;
        let kind = component.get("component").and_then(Value::as_str);
        node.kind = kind.map(str::to_owned);
        node.metadata = component.get("metadata").cloned();
        let mut reads = Reads::default();
        node.accessibility =
            self.accessibility(node, component.get("accessibility"), &mut reads)?;
        let Some(def) = kind.and_then(|kind| catalog.component(kind)) else {
            node.state = NodeState::UnknownType;
            if self.first_unknown(&node.component_id, kind) {
                let failure = ProcessFailure::UnknownComponentType {
                    id: (&node.component_id).into(),
                    kind: kind.unwrap_or_default().into(),
                };
                self.delta
                    .outcome
                    .errors
                    .push(Error::from(failure).with_surface(surface.id()));
            }
            return Ok(reads);
        };
        node.state = NodeState::Resolved;
        node.props = self.props(node, component, def.props(), &mut reads)?;
        let checkable = def.props().iter().any(|spec| spec.kind == PropKind::Checks);
        node.validation = if checkable {
            self.checks(node, component, &mut reads)?
        } else {
            None
        };
        Ok(reads)
    }

    /// `binding` evaluated in `node`'s scope.
    ///
    /// What it read and asked for goes to `reads` and its errors and calls to the delta's outcome;
    /// the returned value carries neither.
    ///
    /// # Errors
    ///
    /// The refusal of a binding no message may carry (an index outside a template, a syntax error).
    pub(super) fn evaluate(
        &mut self,
        node: &Node,
        binding: &Value,
        reads: &mut Reads,
    ) -> Result<Resolved, Error> {
        let spec = ScopeSpec {
            base: node.data_path.clone(),
            index: node.items.last().copied(),
        };
        let mut resolved = (self.eval)(binding, spec);
        if let Some(refusal) = refusal(&resolved) {
            return Err(refusal);
        }
        reads.paths.append(&mut resolved.reads);
        reads.calls.append(&mut resolved.calls);
        self.delta
            .outcome
            .merge(std::mem::take(&mut resolved.outcome));
        Ok(resolved)
    }

    /// What the checks of `component` give for `node`, or `None` when it lists none.
    pub(super) fn checks(
        &mut self,
        node: &Node,
        component: &Map<String, Value>,
        reads: &mut Reads,
    ) -> Result<Option<Validation>, Error> {
        let rules = match component.get("checks") {
            Some(Value::Array(rules)) if !rules.is_empty() => rules,
            _ => return Ok(None),
        };
        let mut results = Vec::new();
        for rule in rules {
            // The catalog schema requires a `condition` and types `message` as a string, and the
            // processor refuses a component that breaks either before a node is built, so the
            // `Null` (a failed check) and the ignored `message` below cannot come from a message.
            let condition = rule.get("condition").unwrap_or(&Value::Null);
            let resolved = self.evaluate(node, condition, reads)?;
            // A call that waits has not failed yet.
            if resolved.pending {
                continue;
            }
            let message = rule.get("message").and_then(Value::as_str);
            let result = CheckResult::read(&resolved.value, message);
            if !result.valid {
                results.push(result);
            }
        }
        Ok(Some(Validation::of(results)))
    }

    /// The props `specs` name, one per top-level property the component carries.
    fn props(
        &mut self,
        node: &Node,
        component: &Map<String, Value>,
        specs: &[PropSpec],
        reads: &mut Reads,
    ) -> Result<Vec<(String, Prop)>, Error> {
        let specs: Vec<&PropSpec> = specs
            .iter()
            .filter(|spec| spec.kind != PropKind::Checks)
            .collect();
        let keys = first_keys(specs.iter().map(|spec| &spec.steps[..]));
        let mut props = Vec::with_capacity(keys.len());
        for key in keys {
            let Some(value) = component.get(key) else {
                continue;
            };
            let under: Vec<(&[SlotStep], PropKind)> = specs
                .iter()
                .filter(
                    |spec| matches!(spec.steps.first(), Some(SlotStep::Key(first)) if first == key),
                )
                .map(|spec| (&spec.steps[1..], spec.kind))
                .collect();
            props.push((key.to_owned(), self.prop(node, value, &under, reads)?));
        }
        Ok(props)
    }

    /// The prop at `value`, whose positions below it are `specs`.
    fn prop(
        &mut self,
        node: &Node,
        value: &Value,
        specs: &[(&[SlotStep], PropKind)],
        reads: &mut Reads,
    ) -> Result<Prop, Error> {
        let leaf = specs
            .iter()
            .filter(|(steps, _)| steps.is_empty())
            .map(|(_, kind)| *kind)
            .find(|kind| fits(*kind, value));
        if let Some(kind) = leaf {
            return self.leaf(node, value, kind, reads);
        }
        match value {
            Value::Object(map) if specs.iter().any(|(steps, _)| !steps.is_empty()) => {
                let keys = first_keys(specs.iter().map(|(steps, _)| *steps));
                let mut fields = Vec::new();
                for &key in &keys {
                    let Some(inner) = map.get(key) else { continue };
                    let below = below(
                        specs,
                        |step| matches!(step, SlotStep::Key(first) if first == key),
                    );
                    fields.push((key.to_owned(), self.prop(node, inner, &below, reads)?));
                }
                for (key, inner) in map {
                    if !keys.contains(&key.as_str()) {
                        fields.push((key.clone(), plain(inner)));
                    }
                }
                Ok(Prop::Object(fields))
            }
            Value::Array(items) => {
                let mut list = Vec::with_capacity(items.len());
                for (at, item) in items.iter().enumerate() {
                    let below = below(specs, |step| match step {
                        SlotStep::Items => true,
                        SlotStep::Index(index) => *index == at,
                        SlotStep::Key(_) => false,
                    });
                    list.push(self.prop(node, item, &below, reads)?);
                }
                Ok(Prop::List(list))
            }
            other => Ok(plain(other)),
        }
    }

    /// The prop of kind `kind` at `value`.
    fn leaf(
        &mut self,
        node: &Node,
        value: &Value,
        kind: PropKind,
        reads: &mut Reads,
    ) -> Result<Prop, Error> {
        match (kind, value) {
            (PropKind::Binding(dyn_type), _) => {
                let resolved = self.evaluate(node, value, reads)?;
                let write = bare_path(value, &node.data_path);
                let value = if resolved.pending || resolved.failed {
                    Value::Null
                } else {
                    match dyn_type {
                        DynType::Boolean => Value::Bool(coerce::boolean(&resolved.value)),
                        DynType::String => string_value(resolved.value, value),
                        _ => resolved.value,
                    }
                };
                Ok(Prop::Binding { value, write })
            }
            (PropKind::Child, Value::String(id)) => {
                Ok(Prop::Node(self.child(id, &node.data_path, &node.items)?))
            }
            (PropKind::Children, Value::Array(items)) => {
                let mut children = Vec::with_capacity(items.len());
                for item in items {
                    // A non-string item is no id; the catalog's schema refuses such a list before a build, so
                    // none reaches here.
                    if let Value::String(id) = item {
                        children.push(self.child(id, &node.data_path, &node.items)?);
                    }
                }
                Ok(Prop::Nodes(children))
            }
            (PropKind::Children, Value::Object(template)) => self.template(node, template, reads),
            // A list that is neither is refused by the catalog's schema before a build.
            (PropKind::Children, _) => Ok(Prop::Nodes(Vec::new())),
            (PropKind::Action, _) => Ok(Prop::Action(value.clone())),
            _ => Ok(plain(value)),
        }
    }
}

/// `resolved` for a `DynamicString` position whose binding is `binding`: text, except the
/// boolean a function call returns, such as `and`, which a renderer shows as it likes. A bare
/// path to a boolean in the data model is text.
fn string_value(resolved: Value, binding: &Value) -> Value {
    match resolved {
        Value::Bool(_) if binding.get("@call").is_some() => resolved,
        other => Value::String(coerce::text(&other)),
    }
}

/// The failure that refuses the message when `resolved` met one a node build cannot report.
///
/// A node outside every template has no position to read, and a template that does not parse
/// has no text to show: the message is refused, as a `ValidationError`. That holds for a
/// template a function parses from data too, so a write that makes one unparsable is refused
/// and undone. A template over the expression limits is no syntax error: it stays an ordinary
/// evaluation error.
pub(super) fn refusal(resolved: &Resolved) -> Option<Error> {
    resolved.outcome.errors.iter().find_map(|error| {
        if error.is_index_outside_template() {
            Some(ProcessFailure::IndexOutsideTemplate.into())
        } else if error.is_expression_syntax() {
            Some(
                ProcessFailure::TemplateSyntax {
                    reason: error.to_string().as_str().into(),
                }
                .into(),
            )
        } else {
            None
        }
    })
}

/// The id of the instance of component `id` inside the template items `items`.
fn instance_id(id: &str, items: &[usize]) -> String {
    let mut instance = id.to_owned();
    for item in items {
        instance.push('_');
        instance.push_str(&item.to_string());
    }
    instance
}

/// The distinct keys that start `paths`, in order of first appearance.
fn first_keys<'s>(paths: impl IntoIterator<Item = &'s [SlotStep]>) -> Vec<&'s str> {
    let mut keys: Vec<&str> = Vec::new();
    for path in paths {
        if let Some(SlotStep::Key(key)) = path.first()
            && !keys.contains(&key.as_str())
        {
            keys.push(key);
        }
    }
    keys
}

/// The specs of `specs` whose first step `at` accepts, without that step.
fn below<'s>(
    specs: &[(&'s [SlotStep], PropKind)],
    at: impl Fn(&SlotStep) -> bool,
) -> Vec<(&'s [SlotStep], PropKind)> {
    specs
        .iter()
        .filter(|(steps, _)| steps.first().is_some_and(&at))
        .map(|(steps, kind)| (&steps[1..], *kind))
        .collect()
}

/// Whether a position of `kind` can hold `value`.
fn fits(kind: PropKind, value: &Value) -> bool {
    match kind {
        PropKind::Child => value.is_string(),
        PropKind::Children => value.is_array() || value.is_object(),
        PropKind::Action => value.is_object(),
        PropKind::Binding(_) | PropKind::Plain => true,
        PropKind::Checks => false,
    }
}

/// `value` as a plain prop, its `@@` keys unescaped.
fn plain(value: &Value) -> Prop {
    let mut value = value.clone();
    unescape_deep(&mut value);
    Prop::Plain(value)
}

/// The absolute path of `value` when it is a bare `{"@path": p}` binding.
fn bare_path(value: &Value, base: &Pointer) -> Option<Pointer> {
    let map = value.as_object().filter(|map| map.len() == 1)?;
    let path = map.get(PATH_KEY)?.as_str()?;
    resolve_path(path, base).ok()
}
