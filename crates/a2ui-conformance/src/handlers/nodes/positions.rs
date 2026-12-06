//! The addresses a `resolve_nodes` case names nodes by, and the props it compares.
//!
//! An address is a position in the tree, `root`, `root/child` or `root/children/0`: the root
//! plus, per step down, a prop name and an index or field name where the prop holds several.

use std::collections::{BTreeMap, HashMap};

use a2ui_runtime::{MessageProcessor, Node, NodeId, NodeState, Prop};
use serde_json::{Map, Value, json};

/// The mounted positions of one surface: each address and the node standing there.
#[derive(Debug, Default)]
pub struct Positions {
    by_address: BTreeMap<String, NodeId>,
    by_node: HashMap<NodeId, String>,
}

impl Positions {
    /// The positions of `surface`, walking its tree from the root.
    ///
    /// A node reached from two places is an error: positions must hold distinct nodes.
    pub fn of(processor: &MessageProcessor, surface: &str) -> Result<Self, String> {
        let mut positions = Self::default();
        if let Some(root) = processor.root(surface) {
            positions.visit(processor, surface, root, "root".to_owned())?;
        }
        Ok(positions)
    }

    fn visit(
        &mut self,
        processor: &MessageProcessor,
        surface: &str,
        id: NodeId,
        address: String,
    ) -> Result<(), String> {
        let node = processor
            .node(surface, id)
            .ok_or_else(|| format!("{address}: the tree holds a node the surface does not"))?;
        if let Some(first) = self.by_node.insert(id, address.clone()) {
            return Err(format!("{address} and {first} are one node"));
        }
        self.by_address.insert(address.clone(), id);
        for (name, prop) in &node.props {
            self.descend(processor, surface, prop, &format!("{address}/{name}"))?;
        }
        Ok(())
    }

    fn descend(
        &mut self,
        processor: &MessageProcessor,
        surface: &str,
        prop: &Prop,
        address: &str,
    ) -> Result<(), String> {
        match prop {
            Prop::Node(id) => self.visit(processor, surface, *id, address.to_owned()),
            Prop::Nodes(ids) => ids.iter().enumerate().try_for_each(|(index, id)| {
                self.visit(processor, surface, *id, format!("{address}/{index}"))
            }),
            Prop::List(items) => items.iter().enumerate().try_for_each(|(index, item)| {
                self.descend(processor, surface, item, &format!("{address}/{index}"))
            }),
            Prop::Object(fields) => fields.iter().try_for_each(|(name, item)| {
                self.descend(processor, surface, item, &format!("{address}/{name}"))
            }),
            Prop::Plain(_) | Prop::Binding { .. } | Prop::Action(_) => Ok(()),
        }
    }

    /// The addresses, in order.
    pub fn addresses(&self) -> impl Iterator<Item = &str> {
        self.by_address.keys().map(String::as_str)
    }

    /// The node at `address`.
    pub fn node(&self, address: &str) -> Option<NodeId> {
        self.by_address.get(address).copied()
    }

    /// Where `node` stands.
    pub fn address(&self, node: NodeId) -> Option<&str> {
        self.by_node.get(&node).map(String::as_str)
    }

    /// Every node and the address it stands at.
    pub fn nodes(&self) -> impl Iterator<Item = (NodeId, &str)> {
        self.by_node
            .iter()
            .map(|(id, address)| (*id, address.as_str()))
    }

    /// What a case may assert of `node`: `component_id`, `type`, `state`, `data_path` and `props`.
    pub fn shown(&self, node: &Node) -> Result<Map<String, Value>, String> {
        let state = match node.state {
            NodeState::Resolved => "resolved",
            NodeState::Pending => "pending",
            NodeState::UnknownType => "unknown-type",
            _ => {
                return Err(format!(
                    "'{}': a node state the harness does not name",
                    node.component_id
                ));
            }
        };
        let mut props = Map::new();
        for (name, prop) in &node.props {
            props.insert(name.clone(), self.prop(prop)?);
        }
        let mut shown = Map::new();
        shown.insert("component_id".to_owned(), json!(node.component_id));
        shown.insert("type".to_owned(), json!(node.kind));
        shown.insert("state".to_owned(), json!(state));
        shown.insert("data_path".to_owned(), json!(node.data_path.to_string()));
        shown.insert("props".to_owned(), Value::Object(props));
        shown.insert(
            "metadata".to_owned(),
            node.metadata.clone().unwrap_or(Value::Null),
        );
        Ok(shown)
    }

    /// A prop as a case writes it: a binding as `{value, writable}`, a child as `{node: address}`,
    /// an action as `{action: true}`, anything else as its JSON.
    fn prop(&self, prop: &Prop) -> Result<Value, String> {
        let at = |id: &NodeId| {
            self.address(*id)
                .map(|address| json!({"node": address}))
                .ok_or_else(|| "a prop holds a node that stands nowhere".to_owned())
        };
        Ok(match prop {
            Prop::Plain(value) => value.clone(),
            Prop::Binding { value, write, .. } => {
                json!({"value": value, "writable": write.is_some()})
            }
            Prop::Node(id) => at(id)?,
            Prop::Nodes(ids) => Value::Array(ids.iter().map(at).collect::<Result<_, _>>()?),
            Prop::List(items) => Value::Array(
                items
                    .iter()
                    .map(|item| self.prop(item))
                    .collect::<Result<_, _>>()?,
            ),
            Prop::Object(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(name, item)| Ok((name.clone(), self.prop(item)?)))
                    .collect::<Result<_, String>>()?,
            ),
            Prop::Action(_) => json!({"action": true}),
        })
    }
}
