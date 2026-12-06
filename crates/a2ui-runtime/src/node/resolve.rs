//! Builds the tree of a surface: expands children from `root` and reads each node's props.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::{Node, NodeId, NodeIds, NodeState, NodeTree, Prop};
use crate::catalog::{CatalogSet, DynType, PropKind, PropSpec, SlotStep};
use crate::coerce;
use crate::context::resolve_path;
use crate::error::{Error, ProcessFailure};
use crate::keys::PATH_KEY;
use crate::pointer::Pointer;
use crate::processor::{Outcome, Pass, Resolved, ScopeSpec, component_catalog, state_limit};
use crate::rpc::CallKey;
use crate::surface::{Surface, unescape_deep};

/// What a tree is built from.
pub(crate) struct Inputs<'a> {
    /// The surface, not yet held by the processor.
    pub(crate) surface: &'a Surface,
    /// The catalogs its components are looked up in.
    pub(crate) catalogs: &'a CatalogSet,
    /// The most nodes the tree may hold.
    pub(crate) max_nodes: usize,
}

/// A tree and what building it produced: calls sent and errors to report.
pub(crate) struct Built {
    pub(crate) tree: NodeTree,
    pub(crate) outcome: Outcome,
}

/// Builds the tree of `inputs.surface`, evaluating each binding with `eval`.
///
/// # Errors
///
/// A state limit error when the tree would hold more than `inputs.max_nodes` nodes, noticed as
/// the node past the limit is made.
pub(crate) fn build<E>(inputs: &Inputs<'_>, ids: &mut NodeIds, eval: E) -> Result<Built, Error>
where
    E: FnMut(&Value, ScopeSpec, Pass) -> Resolved,
{
    let mut builder = Builder {
        inputs,
        ids,
        eval,
        made: 0,
        reported: BTreeSet::new(),
        tree: NodeTree::default(),
        outcome: Outcome::default(),
    };
    let root = match inputs.surface.component("root") {
        Some(_) => Some(builder.expand("root")?),
        None => None,
    };
    let Builder {
        mut tree, outcome, ..
    } = builder;
    tree.set_root(root);
    Ok(Built { tree, outcome })
}

/// What one node read while its props were resolved.
#[derive(Default)]
struct Reads {
    paths: Vec<Pointer>,
    calls: Vec<CallKey>,
}

struct Builder<'a, E> {
    inputs: &'a Inputs<'a>,
    ids: &'a mut NodeIds,
    eval: E,
    /// The nodes started so far, finished or not.
    made: usize,
    /// The components reported as of an unknown type, each reported once.
    reported: BTreeSet<String>,
    tree: NodeTree,
    outcome: Outcome,
}

impl<E> Builder<'_, E>
where
    E: FnMut(&Value, ScopeSpec, Pass) -> Resolved,
{
    /// The node of component `id` and, beneath it, the nodes of its children.
    ///
    /// The recursion is as deep as the surface's topology allows, which its checks bound: a
    /// cycle, a self reference or a component too deep never reaches a build.
    fn expand(&mut self, id: &str) -> Result<NodeId, Error> {
        let max = self.inputs.max_nodes;
        if self.made >= max {
            return Err(state_limit("Node", max));
        }
        self.made += 1;
        let node_id = self.ids.next();
        let mut node = Node {
            id: node_id,
            component_id: id.to_owned(),
            instance_id: id.to_owned(),
            kind: None,
            state: NodeState::Pending,
            data_path: Pointer::root(),
            props: Vec::new(),
            metadata: None,
            validation: None,
        };
        // The id is held before its children, so they number after it.
        if let Some(component) = self.inputs.surface.component(id) {
            self.fill(&mut node, component)?;
        }
        self.tree.insert(node);
        Ok(node_id)
    }

    /// Gives `node` the type and props of `component`.
    fn fill(&mut self, node: &mut Node, component: &Map<String, Value>) -> Result<(), Error> {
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
        let Some(def) = kind.and_then(|kind| catalog.component(kind)) else {
            node.state = NodeState::UnknownType;
            if self.reported.insert(node.component_id.clone()) {
                let failure = ProcessFailure::UnknownComponentType {
                    id: (&node.component_id).into(),
                    kind: kind.unwrap_or_default().into(),
                };
                self.outcome
                    .errors
                    .push(Error::from(failure).with_surface(surface.id()));
            }
            return Ok(());
        };
        node.state = NodeState::Resolved;
        let mut reads = Reads::default();
        node.props = self.props(node, component, def.props(), &mut reads)?;
        self.tree.watch(node.id, reads.paths, reads.calls);
        Ok(())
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
                for key in keys {
                    let Some(inner) = map.get(key) else { continue };
                    let below = below(
                        specs,
                        |step| matches!(step, SlotStep::Key(first) if first == key),
                    );
                    fields.push((key.to_owned(), self.prop(node, inner, &below, reads)?));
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
                let spec = ScopeSpec {
                    base: node.data_path.clone(),
                    index: None,
                };
                let resolved = (self.eval)(value, spec, Pass::First);
                let write = bare_path(value, &node.data_path);
                reads.paths.extend(resolved.reads);
                reads.calls.extend(resolved.calls);
                self.outcome.merge(resolved.outcome);
                let value = if resolved.pending {
                    Value::Null
                } else if dyn_type == DynType::Boolean {
                    Value::Bool(coerce::boolean(&resolved.value))
                } else {
                    resolved.value
                };
                Ok(Prop::Binding { value, write })
            }
            (PropKind::Child, Value::String(id)) => Ok(Prop::Node(self.expand(id)?)),
            (PropKind::Children, Value::Array(items)) => {
                let mut children = Vec::with_capacity(items.len());
                for item in items {
                    // A non-string item is no id; the catalog's schema refuses such a list before a build, so
                    // none reaches here.
                    if let Value::String(id) = item {
                        children.push(self.expand(id)?);
                    }
                }
                Ok(Prop::Nodes(children))
            }
            // A template, or a malformed list, holds no node until templates resolve (Plan 5
            // task 8).
            (PropKind::Children, _) => Ok(Prop::Nodes(Vec::new())),
            (PropKind::Action, _) => Ok(Prop::Action(value.clone())),
            _ => Ok(plain(value)),
        }
    }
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
