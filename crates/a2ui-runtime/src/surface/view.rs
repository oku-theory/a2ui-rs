//! A surface with a staged message applied, as a read-only overlay.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use super::{Staged, Surface};

/// A surface as [`Surface::commit`] would leave it, without storing anything.
///
/// A component the message sends is read from it, one it removes is absent, and a new one has
/// the sequence `commit` will give it, so arrival order is a number comparison.
#[derive(Debug)]
pub(crate) struct View<'a> {
    surface: &'a Surface,
    staged: &'a Staged,
    /// The index in `staged.components` of each component id.
    sent: HashMap<&'a str, usize>,
    /// The sequence of each component of the message, in message order.
    sent_seq: Vec<u64>,
    /// The ids the message adds, in the order `commit` appends them.
    fresh: Vec<&'a str>,
    /// The sequence of each id in `fresh`.
    fresh_seq: HashMap<&'a str, u64>,
    /// The stored components the message removes; an id the surface does not store is not here.
    removed: HashSet<&'a str>,
}

impl<'a> View<'a> {
    pub(super) fn new(surface: &'a Surface, staged: &'a Staged) -> Self {
        let mut sent = HashMap::with_capacity(staged.components.len());
        let mut fresh = Vec::new();
        let mut fresh_seq = HashMap::new();
        let mut sent_seq = Vec::with_capacity(staged.components.len());
        for (at, (id, _)) in staged.components.iter().enumerate() {
            sent.insert(id.as_str(), at);
            let seq = match surface.index.get(id) {
                Some(&seq) => seq,
                None => {
                    let seq = surface.next_seq + fresh.len() as u64;
                    fresh_seq.insert(id.as_str(), seq);
                    fresh.push(id.as_str());
                    seq
                }
            };
            sent_seq.push(seq);
        }
        let removed = staged
            .removed
            .iter()
            .map(String::as_str)
            .filter(|id| surface.index.contains_key(*id))
            .collect();
        Self {
            surface,
            staged,
            removed,
            sent,
            sent_seq,
            fresh,
            fresh_seq,
        }
    }

    /// The surface the staged message was sent to.
    pub(crate) fn surface(&self) -> &'a Surface {
        self.surface
    }

    /// The message this view applies.
    pub(crate) fn staged(&self) -> &'a Staged {
        self.staged
    }

    /// The component `id` as the surface would hold it.
    pub(crate) fn get(&self, id: &str) -> Option<&'a Map<String, Value>> {
        if let Some(&at) = self.sent.get(id) {
            return self.staged.components.get(at).map(|(_, map)| map);
        }
        if self.is_removed(id) {
            return None;
        }
        self.surface.component(id)
    }

    /// The arrival sequence of the component `id`, `None` when the view holds none.
    pub(crate) fn seq(&self, id: &str) -> Option<u64> {
        if let Some(&seq) = self.fresh_seq.get(id) {
            return Some(seq);
        }
        if self.is_removed(id) {
            return None;
        }
        self.surface.index.get(id).copied()
    }

    /// The sequence the surface stores `id` at, whether or not the message removes it.
    pub(crate) fn stored_seq(&self, id: &str) -> Option<u64> {
        self.surface.index.get(id).copied()
    }

    /// The id of the component at arrival sequence `seq`.
    pub(crate) fn id_at(&self, seq: u64) -> Option<&'a str> {
        if seq >= self.surface.next_seq {
            let at = usize::try_from(seq - self.surface.next_seq).ok()?;
            return self.fresh.get(at).copied();
        }
        let entry = self.surface.components.get(&seq)?;
        (!self.is_removed(&entry.id)).then_some(entry.id.as_str())
    }

    /// The sequence of each component of the message, in message order.
    pub(crate) fn sent_seqs(&self) -> &[u64] {
        &self.sent_seq
    }

    /// The ids the message adds, in arrival order.
    pub(crate) fn fresh(&self) -> &[&'a str] {
        &self.fresh
    }

    /// The index of `id` among the components of the message.
    pub(crate) fn sent_at(&self, id: &str) -> Option<usize> {
        self.sent.get(id).copied()
    }

    /// Whether the message removes `id`.
    pub(crate) fn is_removed(&self, id: &str) -> bool {
        self.removed.contains(id)
    }

    /// The stored components the message removes.
    pub(crate) fn removed(&self) -> &HashSet<&'a str> {
        &self.removed
    }

    /// How many components the view holds.
    pub(crate) fn len(&self) -> usize {
        self.surface.components.len() + self.fresh.len() - self.removed.len()
    }
}
