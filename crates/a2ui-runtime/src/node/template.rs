//! Expands a template, `{componentId, path}`, into one node per item of the array at `path`.

use serde_json::{Map, Value};

use super::delta::Reads;
use super::resolve::Builder;
use super::{Node, Prop};
use crate::context::resolve_path;
use crate::error::Error;
use crate::pointer::Pointer;
use crate::processor::{Resolved, ScopeSpec};

/// The key of a template naming the child component it repeats.
const COMPONENT_KEY: &str = "componentId";
/// The key of a template naming the array it repeats over.
const PATH_KEY: &str = "path";

impl<E> Builder<'_, E>
where
    E: FnMut(&Value, ScopeSpec) -> Resolved,
{
    /// The nodes of `template`, sitting on `node`: one per item of its array, each with the item
    /// as its data scope and its position in its items.
    ///
    /// A path that names no array, or a template that lacks a part (the catalog's schema refuses
    /// one), expands to nothing. The node reads the array's shape, so it is refreshed when the
    /// array grows, shrinks or is replaced, or an item is written whole. A write below an item
    /// leaves it to the nodes of the item: refreshing this one would cost a pass over every item.
    ///
    /// # Errors
    ///
    /// The error of a `path` that is not a valid pointer, or a node limit error while expanding.
    pub(super) fn template(
        &mut self,
        node: &Node,
        template: &Map<String, Value>,
        reads: &mut Reads,
    ) -> Result<Prop, Error> {
        let (Some(Value::String(child)), Some(Value::String(path))) =
            (template.get(COMPONENT_KEY), template.get(PATH_KEY))
        else {
            return Ok(Prop::Nodes(Vec::new()));
        };
        let surface = self.inputs.surface;
        let array =
            resolve_path(path, &node.data_path).map_err(|e| e.with_surface(surface.id()))?;
        let length = match surface.data_model().get(&array) {
            Some(Value::Array(items)) => items.len(),
            _ => 0,
        };
        reads.shapes.push(array.clone());
        let mut nodes = Vec::with_capacity(length);
        for position in 0..length {
            let item = array.join(&Pointer::parse_relative(&position.to_string())?);
            let mut items = node.items.clone();
            items.push(position);
            nodes.push(self.child(child, &item, &items)?);
        }
        Ok(Prop::Nodes(nodes))
    }
}
