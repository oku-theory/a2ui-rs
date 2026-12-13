//! The tree of nodes a surface resolves to: components with their bindings read and children
//! expanded, which a host renders without reading the protocol.
//!
//! A processor built [`with_nodes(true)`](crate::MessageProcessor::with_nodes) resolves each
//! surface when its `createSurface` is applied. A [`Node`] keeps the definition id and the type
//! of its component, a [`NodeState`], and one [`Prop`] per property the catalog types.

mod accessibility;
mod delta;
mod id;
mod refresh;
mod resolve;
mod template;
mod tree;
mod validation;

use serde_json::Value;

use crate::pointer::Pointer;

pub use accessibility::{Accessibility, Live};
pub(crate) use delta::Delta;
pub use id::NodeId;
pub(crate) use id::NodeIds;
pub(crate) use refresh::{Touched, refresh};
pub(crate) use resolve::Inputs;
pub(crate) use tree::NodeTree;
pub use validation::{CheckResult, Severity, Validation};

/// What a node stands for.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeState {
    /// A component the surface holds, of a type its catalog defines.
    Resolved,
    /// A component the surface does not hold yet: a child named before it arrives.
    Pending,
    /// A component whose type its catalog does not define.
    UnknownType,
}

/// One property of a node, as the catalog types its position.
///
/// It is not `non_exhaustive`: a renderer handles every kind.
#[derive(Clone, Debug, PartialEq)]
pub enum Prop {
    /// A value kept as authored, its `@@` keys unescaped.
    Plain(Value),
    /// A literal, a path or a call, evaluated.
    #[non_exhaustive]
    Binding {
        /// The value, coerced to the type of its position; `null` while a call waits.
        value: Value,
        /// The data path a write goes to, when the binding is a bare path.
        write: Option<Pointer>,
    },
    /// One child.
    Node(NodeId),
    /// Children, in the order the component lists them.
    Nodes(Vec<NodeId>),
    /// The items of an array position.
    List(Vec<Prop>),
    /// The named fields of an object position: the typed ones in catalog order, then the rest
    /// as plain values.
    Object(Vec<(String, Prop)>),
    /// An action as sent; its context is read when it runs.
    Action(Value),
}

impl Prop {
    /// Adds the nodes this prop holds, in order, to `out`.
    fn collect_nodes(&self, out: &mut Vec<NodeId>) {
        match self {
            Prop::Node(node) => out.push(*node),
            Prop::Nodes(nodes) => out.extend(nodes),
            Prop::List(items) => items.iter().for_each(|item| item.collect_nodes(out)),
            Prop::Object(fields) => fields
                .iter()
                .for_each(|(_, field)| field.collect_nodes(out)),
            Prop::Plain(_) | Prop::Binding { .. } | Prop::Action(_) => {}
        }
    }
}

/// One node of a surface's tree.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// The node's identity.
    pub id: NodeId,
    /// The id of the component this node resolves.
    pub component_id: String,
    /// The id of this node among the instances of that component.
    pub instance_id: String,
    /// The component's type; `None` for a [`NodeState::Pending`] node.
    pub kind: Option<String>,
    /// What the node stands for.
    pub state: NodeState,
    /// Where relative paths of its bindings start.
    pub data_path: Pointer,
    /// Its properties, one per top-level property the component's catalog declares.
    ///
    /// They follow the catalog's walk order, then its plain properties by name. A property the
    /// catalog does not declare, which permissive rules allow, is not carried. A node of a
    /// component of unknown type has none.
    pub props: Vec<(String, Prop)>,
    /// The component's `metadata` key, kept as sent (the schema validator refuses a message
    /// whose metadata is not an object). It is not a prop; an update omitting it clears it.
    pub metadata: Option<Value>,
    /// The component's `accessibility` key, read in the node's scope; `None` without the key.
    ///
    /// A path or a call in `label`, `description` or `hidden` gives what it reads, and `None`
    /// while a call waits, after it failed or when a path is unset. For `hidden` that reads as
    /// not hidden, deliberately: it fails open (see [`Accessibility`]). A change to it, whether
    /// the component or what it reads changed, sets `accessibility` on the node's `Updated`
    /// change; it is never named among the `props`, even when the catalog declares an
    /// `accessibility` property.
    ///
    /// It is not a prop; an update omitting it clears it.
    pub accessibility: Option<Accessibility>,
    /// The result of its checks, when it has any.
    pub validation: Option<Validation>,
    /// The positions of the template items around it, outermost first; empty outside templates.
    ///
    /// The last is what `@index` reads, and all of them suffix the instance id.
    pub(crate) items: Vec<usize>,
}

impl Node {
    /// The nodes this node's props hold, in prop order.
    pub(crate) fn children(&self) -> Vec<NodeId> {
        let mut children = Vec::new();
        for (_, prop) in &self.props {
            prop.collect_nodes(&mut children);
        }
        children
    }

    /// The property called `name`, if the node has it.
    pub fn prop(&self, name: &str) -> Option<&Prop> {
        self.props
            .iter()
            .find(|(held, _)| held == name)
            .map(|(_, prop)| prop)
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
