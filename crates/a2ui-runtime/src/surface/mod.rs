//! The state a processor keeps per surface.

pub(crate) mod graph;
mod view;

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value};

use crate::data::DataModel;
use crate::message::CreateSurface;
pub(crate) use graph::{Graph, GraphDelta};
pub(crate) use view::View;

/// One surface a processor holds: its settings, components and data model.
///
/// It names its default catalog by id; the processor's `CatalogSet` holds the catalogs. It
/// keeps each component as sent, in arrival order; one sent again replaces it in place.
#[derive(Debug)]
#[non_exhaustive]
pub struct Surface {
    id: String,
    catalog_id: Option<String>,
    sends_data_model: bool,
    metadata: Option<Map<String, Value>>,
    data_model: DataModel,
    /// Each component by arrival sequence; a removed component's sequence is released.
    components: BTreeMap<u64, Entry>,
    /// The sequence of each component id.
    index: HashMap<String, u64>,
    /// The sequence the next new component takes.
    next_seq: u64,
    graph: Graph,
}

/// One stored component: its id and its entries as sent.
#[derive(Debug)]
struct Entry {
    id: String,
    component: Map<String, Value>,
}

/// Components checked for a surface, stored by [`Surface::commit`].
#[derive(Debug, Default)]
pub(crate) struct Staged {
    /// Each component's id and entries, in message order; ids are distinct.
    pub(crate) components: Vec<(String, Map<String, Value>)>,
    /// The ids of stored components to remove, distinct from the ids above.
    pub(crate) removed: Vec<String>,
}

impl Surface {
    /// The surface a `createSurface` message describes.
    pub(crate) fn new(create: &CreateSurface) -> Self {
        let data_model = create.data_model.clone().map(Value::Object);
        Self {
            id: create.surface_id.clone(),
            catalog_id: create.catalog_id.clone(),
            sends_data_model: create.send_data_model,
            metadata: create.metadata.clone(),
            data_model: data_model.map_or_else(DataModel::default, DataModel::new),
            components: BTreeMap::new(),
            index: HashMap::new(),
            next_seq: 0,
            graph: Graph::default(),
        }
    }

    /// The surface id.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The default catalog id; `Some("")` when the message named an empty one.
    pub fn catalog_id(&self) -> Option<&str> {
        self.catalog_id.as_deref()
    }

    /// Whether the renderer sends the data model back to the agent.
    pub fn sends_data_model(&self) -> bool {
        self.sends_data_model
    }

    /// The metadata `createSurface` gave, if any.
    pub fn metadata(&self) -> Option<&Map<String, Value>> {
        self.metadata.as_ref()
    }

    /// The surface's data model.
    pub fn data_model(&self) -> &DataModel {
        &self.data_model
    }

    /// The components, as sent, in arrival order.
    pub fn components(&self) -> impl ExactSizeIterator<Item = &Map<String, Value>> {
        self.components.values().map(|entry| &entry.component)
    }

    /// The component whose id is `id`, as sent.
    pub fn component(&self, id: &str) -> Option<&Map<String, Value>> {
        let seq = self.index.get(id)?;
        self.components.get(seq).map(|entry| &entry.component)
    }

    /// The component `id`, with one `@` stripped from each key starting `@@`.
    ///
    /// Keys at every depth are unescaped; values are untouched.
    pub fn unescaped_component(&self, id: &str) -> Option<Map<String, Value>> {
        let mut component = Value::Object(self.component(id)?.clone());
        unescape_deep(&mut component);
        match component {
            Value::Object(map) => Some(map),
            _ => None,
        }
    }

    /// The component graph the stored components make.
    pub(crate) fn graph(&self) -> &Graph {
        &self.graph
    }

    /// The surface as `commit(staged)` would leave it, without storing anything.
    pub(crate) fn view<'a>(&'a self, staged: &'a Staged) -> View<'a> {
        View::new(self, staged)
    }

    /// Stores `staged` and applies the graph changes `delta` describes.
    ///
    /// A component with a known id replaces it in place, others are appended, and removed ones
    /// release their position. `delta` is the one the surface's graph staged for `staged`.
    pub(crate) fn commit(&mut self, staged: Staged, delta: GraphDelta) {
        for id in &staged.removed {
            if let Some(seq) = self.index.remove(id) {
                self.components.remove(&seq);
            }
        }
        for (id, component) in staged.components {
            match self.index.get(&id) {
                Some(seq) => {
                    if let Some(entry) = self.components.get_mut(seq) {
                        entry.component = component;
                    }
                }
                None => {
                    let seq = self.next_seq;
                    self.next_seq += 1;
                    self.index.insert(id.clone(), seq);
                    self.components.insert(seq, Entry { id, component });
                }
            }
        }
        self.graph.commit(delta);
    }

    pub(crate) fn data_model_mut(&mut self) -> &mut DataModel {
        &mut self.data_model
    }
}

/// Strips one `@` from each key starting `@@`, at every depth of `root`; values are untouched.
pub(crate) fn unescape_deep(root: &mut Value) {
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        match node {
            Value::Object(map) => {
                unescape_keys(map);
                pending.extend(map.values_mut());
            }
            Value::Array(items) => pending.extend(items.iter_mut()),
            _ => {}
        }
    }
}

/// Strips one `@` from each key of `map` starting `@@`.
fn unescape_keys(map: &mut Map<String, Value>) {
    for (key, value) in std::mem::take(map) {
        let key = match key.strip_prefix('@') {
            Some(rest) if rest.starts_with('@') => rest.to_owned(),
            _ => key,
        };
        map.insert(key, value);
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
