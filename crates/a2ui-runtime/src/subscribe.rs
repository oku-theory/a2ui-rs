//! Path observers that a [`Write`] notifies when their value changes.

use std::collections::BTreeMap;

use crate::data::{DataModel, Write};
use crate::pointer::Pointer;

/// Observers keyed by `K`, each watching one pointer.
///
/// A write finds its observers through a pointer-ordered index: the watchers of the written
/// path's ancestors by lookup, those of its descendants by one range, never by scanning them all.
#[derive(Debug, Clone)]
pub struct Watchers<K> {
    /// The observers at each watched pointer, as `(registration number, key)` in that order.
    by_path: BTreeMap<Pointer, Vec<(u64, K)>>,
    /// The pointers each key watches, to find its entries in `by_path`.
    by_key: BTreeMap<K, Vec<Pointer>>,
    next: u64,
}

impl<K> Default for Watchers<K> {
    fn default() -> Self {
        Self {
            by_path: BTreeMap::new(),
            by_key: BTreeMap::new(),
            next: 0,
        }
    }
}

impl<K: Clone + Ord> Watchers<K> {
    /// Registers `key` as an observer of `path`; keys may repeat.
    pub fn watch(&mut self, key: K, path: Pointer) {
        self.next += 1;
        self.by_key
            .entry(key.clone())
            .or_default()
            .push(path.clone());
        self.by_path.entry(path).or_default().push((self.next, key));
    }

    /// Removes every observer registered under `key`; an unknown key changes nothing.
    pub fn unwatch(&mut self, key: &K) {
        let Some(paths) = self.by_key.remove(key) else {
            return;
        };
        for path in paths {
            if let Some(entries) = self.by_path.get_mut(&path) {
                entries.retain(|(_, held)| held != key);
                if entries.is_empty() {
                    self.by_path.remove(&path);
                }
            }
        }
    }

    /// Removes every observer.
    pub fn clear(&mut self) {
        // `next` keeps counting: it only orders entries, so it need not restart.
        self.by_path.clear();
        self.by_key.clear();
    }

    /// The keys whose watched value `write` changed, one per observer, in order.
    pub fn notified(&self, write: &Write, model: &DataModel) -> Vec<K> {
        self.matching(write.path())
            .into_iter()
            .filter(|(_, path, _)| write.changes(path, model))
            .map(|(_, _, key)| key.clone())
            .collect()
    }

    /// The keys watching `path`, an ancestor of it or a descendant of it, in registration order.
    #[cfg(test)]
    pub(crate) fn candidates(&self, path: &Pointer) -> Vec<K> {
        self.matching(path)
            .into_iter()
            .map(|(_, _, key)| key.clone())
            .collect()
    }

    /// The observers `(registration number, watched pointer, key)` a write at `path` can touch.
    fn matching(&self, path: &Pointer) -> Vec<(u64, &Pointer, &K)> {
        let segments = path.segments();
        let mut found = Vec::new();
        for depth in 0..=segments.len() {
            let ancestor = path.prefix(depth);
            if let Some((watched, entries)) = self.by_path.get_key_value(&ancestor) {
                found.extend(entries.iter().map(|(seq, key)| (*seq, watched, key)));
            }
        }
        // Pointers order by their segments, so the descendants of `path` follow it in one run.
        for (watched, entries) in self.by_path.range(path.clone()..) {
            if !watched.starts_with(path) {
                break;
            }
            if watched != path {
                found.extend(entries.iter().map(|(seq, key)| (*seq, watched, key)));
            }
        }
        found.sort_by_key(|(seq, _, _)| *seq);
        found
    }
}

#[cfg(test)]
#[path = "subscribe_tests.rs"]
mod tests;
