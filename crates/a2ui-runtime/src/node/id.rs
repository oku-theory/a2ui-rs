//! The identity of a node.

/// Names one node of a surface's tree; opaque, and never reused by a processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(u64);

impl NodeId {
    /// The id as a number, for logs and as a key a host keeps beside the node.
    ///
    /// Ids grow in the order the processor makes nodes, across all its surfaces.
    pub fn get(self) -> u64 {
        self.0
    }
}

/// Hands out each [`NodeId`] once.
#[derive(Debug, Default)]
pub(crate) struct NodeIds {
    next: u64,
}

impl NodeIds {
    /// The next id, which no earlier call returned.
    pub(crate) fn next(&mut self) -> NodeId {
        self.next += 1;
        NodeId(self.next)
    }
}

#[cfg(test)]
#[path = "id_tests.rs"]
mod tests;
