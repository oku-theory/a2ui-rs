//! The surface data model: one JSON document read and written by pointer.

use serde_json::{Map, Value};

use crate::error::{Error, IndexOutOfRangeSnafu, NonNumericSegmentSnafu, TraversePrimitiveSnafu};
use crate::pointer::{ListIndex, Pointer, list_index};

/// A JSON document owned by one surface, addressed by [`Pointer`].
#[derive(Debug, Clone, PartialEq)]
pub struct DataModel {
    root: Value,
}

/// A committed change: the written path and the value it held before.
#[derive(Debug, Clone, PartialEq)]
pub struct Write {
    path: Pointer,
    before: Option<Value>,
}

impl Default for DataModel {
    fn default() -> Self {
        Self {
            root: Value::Object(Map::new()),
        }
    }
}

impl DataModel {
    /// A model holding `root`; a `null` root becomes an empty object.
    pub fn new(root: Value) -> Self {
        if root.is_null() {
            Self::default()
        } else {
            Self { root }
        }
    }

    /// The whole document.
    pub(crate) fn root(&self) -> &Value {
        &self.root
    }

    /// The value at `path`; a missing or `null` value is `None`.
    pub fn get(&self, path: &Pointer) -> Option<&Value> {
        descend(&self.root, path.segments())
    }

    /// Writes `value` at `path`, creating missing containers on the way.
    ///
    /// A `null` value deletes. Returns `None` when nothing changed.
    pub fn set(&mut self, path: &Pointer, value: Value) -> Result<Option<Write>, Error> {
        if value.is_null() {
            return self.delete(path);
        }
        let before = self.get(path).cloned();
        if before.as_ref() == Some(&value) {
            return Ok(None);
        }
        self.check_writable(path)?;
        match path.segments().split_last() {
            None => self.root = value,
            Some((last, parents)) => {
                let mut node = &mut self.root;
                for (depth, segment) in parents.iter().enumerate() {
                    let list_next = index_like(&path.segments()[depth + 1]);
                    node = container(slot(node, segment, path)?, list_next);
                }
                *slot(node, last, path)? = value;
            }
        }
        Ok(Some(Write {
            path: path.clone(),
            before,
        }))
    }

    /// Removes the value at `path`; deleting the root resets it to `{}`.
    pub fn delete(&mut self, path: &Pointer) -> Result<Option<Write>, Error> {
        let Some(before) = self.get(path).cloned() else {
            return Ok(None);
        };
        let write = Write {
            path: path.clone(),
            before: Some(before),
        };
        let Some((last, parents)) = path.segments().split_last() else {
            self.root = Value::Object(Map::new());
            return Ok(Some(write));
        };
        let mut node = &mut self.root;
        for segment in parents {
            node = slot(node, segment, path)?;
        }
        match node {
            Value::Object(map) => {
                map.remove(last);
            }
            other => *slot(other, last, path)? = Value::Null,
        }
        Ok(Some(write))
    }

    /// Fails like `set` would, without changing anything.
    fn check_writable(&self, path: &Pointer) -> Result<(), Error> {
        self.walk_writable(path, |_, _| {})
    }

    /// Walks `path` as `set` would, failing where it would.
    ///
    /// `visit` sees the depth of each segment whose container exists, with that container and
    /// the slot the segment takes in it; none is seen past the first missing or `null` slot.
    fn walk_writable<'a>(
        &'a self,
        path: &'a Pointer,
        mut visit: impl FnMut(usize, Parent<'a>),
    ) -> Result<(), Error> {
        let mut node = Some(&self.root);
        for (depth, segment) in path.segments().iter().enumerate() {
            node = match node {
                Some(Value::Object(map)) => {
                    visit(depth, Parent::Object(map, segment));
                    map.get(segment.as_str()).filter(|value| !value.is_null())
                }
                Some(Value::Array(items)) => match list_index(segment) {
                    ListIndex::At(index) => {
                        visit(depth, Parent::List(items, index));
                        items.get(index).filter(|value| !value.is_null())
                    }
                    ListIndex::TooLarge => return Err(out_of_range(path, segment)),
                    ListIndex::NotIndex => return Err(non_numeric(path, segment)),
                },
                Some(_) => return Err(primitive(path, segment)),
                None if list_index(segment) == ListIndex::TooLarge => {
                    return Err(out_of_range(path, segment));
                }
                None => None,
            };
        }
        Ok(())
    }

    /// Writes a non-`null` `value` at `path` as `set` does, returning how to undo it exactly.
    ///
    /// The [`Undo`] restores the first slot the write changed as it was, `null` entries and
    /// list lengths included, so containers the write created go too. `None`: nothing changed.
    pub(crate) fn set_undoable(
        &mut self,
        path: &Pointer,
        value: Value,
    ) -> Result<Option<(Undo, Write)>, Error> {
        let mut point = None;
        self.walk_writable(path, |depth, parent| point = Some((depth, parent)))?;
        let undo = match point {
            None => Undo::Root(self.root.clone()),
            Some((depth, Parent::Object(map, key))) => Undo::Slot {
                path: path.clone(),
                depth,
                previous: map
                    .get(key)
                    .cloned()
                    .map_or(Previous::Absent, Previous::Value),
            },
            Some((depth, Parent::List(items, index))) => Undo::Slot {
                path: path.clone(),
                depth,
                previous: items
                    .get(index)
                    .cloned()
                    .map_or(Previous::Length(items.len()), Previous::Value),
            },
        };
        Ok(self.set(path, value)?.map(|write| (undo, write)))
    }

    /// Puts back what the write `undo` came from changed.
    pub(crate) fn undo(&mut self, undo: Undo) -> Result<(), Error> {
        let (path, depth, previous) = match undo {
            Undo::Root(root) => {
                self.root = root;
                return Ok(());
            }
            Undo::Slot {
                path,
                depth,
                previous,
            } => (path, depth, previous),
        };
        let segments = path.segments();
        let mut node = &mut self.root;
        for segment in &segments[..depth] {
            node = slot(node, segment, &path)?;
        }
        let segment = &segments[depth];
        match (previous, node) {
            (Previous::Value(value), node) => *slot(node, segment, &path)? = value,
            (Previous::Absent, Value::Object(map)) => {
                map.remove(segment.as_str());
            }
            (Previous::Length(len), Value::Array(items)) => items.truncate(len),
            // A write changes what lies under its slot, never the kind of the slot's parent.
            (Previous::Absent | Previous::Length(_), _) => return Err(primitive(&path, segment)),
        }
        Ok(())
    }

    /// Whether the model weighs more than `limit` nodes, strings weighed by length.
    pub(crate) fn weighs_more_than(&self, limit: usize) -> bool {
        crate::limits::weighs_more_than(&self.root, limit)
    }
}

/// An existing container `walk_writable` passes through, with the slot the path takes in it.
#[derive(Clone, Copy)]
enum Parent<'a> {
    Object(&'a Map<String, Value>, &'a str),
    List(&'a [Value], usize),
}

/// How to undo one write: the model's old root, or one slot's old state.
#[derive(Debug)]
pub(crate) enum Undo {
    /// The root the write replaced.
    Root(Value),
    /// The slot at `path`'s segment `depth`, under containers that existed before the write.
    Slot {
        path: Pointer,
        depth: usize,
        previous: Previous,
    },
}

/// What a slot held before a write.
#[derive(Debug)]
pub(crate) enum Previous {
    /// A raw value, `null` included.
    Value(Value),
    /// No key in its object.
    Absent,
    /// Past the end of its list, which had this length.
    Length(usize),
}

impl Write {
    /// The pointer that was written.
    pub fn path(&self) -> &Pointer {
        &self.path
    }

    /// The value the written path held before, `None` when it held none.
    pub(crate) fn before(&self) -> Option<&Value> {
        self.before.as_ref()
    }

    /// Whether this write can change the length of the array at `array`, or replace it.
    ///
    /// A write deeper than an item of the array (`/rows/3/name` for `/rows`) cannot: the items
    /// keep their positions. A write at an item, at the array or above it can, and is judged as
    /// [`Write::changes`] judges it.
    pub fn changes_shape(&self, array: &Pointer, model: &DataModel) -> bool {
        let depth = self.path.segments().len();
        let beyond_items = self.path.starts_with(array) && depth > array.segments().len() + 1;
        !beyond_items && self.changes(array, model)
    }

    /// Whether the value at `watched` differs before and after this write.
    pub fn changes(&self, watched: &Pointer, model: &DataModel) -> bool {
        if watched.starts_with(&self.path) {
            let suffix = &watched.segments()[self.path.segments().len()..];
            let before = self
                .before
                .as_ref()
                .and_then(|value| descend(value, suffix));
            before != model.get(watched)
        } else if self.path.starts_with(watched) {
            self.before.as_ref() != model.get(&self.path)
        } else {
            false
        }
    }
}

fn descend<'a>(mut node: &'a Value, segments: &[String]) -> Option<&'a Value> {
    for segment in segments {
        node = match node {
            Value::Object(map) => map.get(segment.as_str())?,
            Value::Array(items) => match list_index(segment) {
                ListIndex::At(index) => items.get(index)?,
                ListIndex::TooLarge | ListIndex::NotIndex => return None,
            },
            _ => return None,
        };
    }
    (!node.is_null()).then_some(node)
}

fn index_like(segment: &str) -> bool {
    list_index(segment) != ListIndex::NotIndex
}

/// The child slot for `segment`, created as `null` when missing.
fn slot<'a>(node: &'a mut Value, segment: &str, path: &Pointer) -> Result<&'a mut Value, Error> {
    match node {
        Value::Object(map) => Ok(map.entry(segment.to_owned()).or_insert(Value::Null)),
        Value::Array(items) => {
            let index = match list_index(segment) {
                ListIndex::At(index) => index,
                ListIndex::TooLarge => return Err(out_of_range(path, segment)),
                ListIndex::NotIndex => return Err(non_numeric(path, segment)),
            };
            if items.len() <= index {
                items.resize(index + 1, Value::Null);
            }
            Ok(&mut items[index])
        }
        _ => Err(primitive(path, segment)),
    }
}

/// Turns an empty slot into a list or object; `check_writable` ruled out primitives.
fn container(slot: &mut Value, list: bool) -> &mut Value {
    if slot.is_null() {
        *slot = if list {
            Value::Array(Vec::new())
        } else {
            Value::Object(Map::new())
        };
    }
    slot
}

fn primitive(path: &Pointer, segment: &str) -> Error {
    TraversePrimitiveSnafu {
        path: path.to_string(),
        segment,
    }
    .build()
    .into()
}

fn non_numeric(path: &Pointer, segment: &str) -> Error {
    NonNumericSegmentSnafu {
        path: path.to_string(),
        segment,
    }
    .build()
    .into()
}

fn out_of_range(path: &Pointer, segment: &str) -> Error {
    IndexOutOfRangeSnafu {
        path: path.to_string(),
        segment,
    }
    .build()
    .into()
}

#[cfg(test)]
#[path = "data_tests.rs"]
mod tests;
