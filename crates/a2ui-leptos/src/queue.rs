//! The host's op queue: a call made while another runs waits for it, never re-enters.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

/// Ops waiting to run, and whether a call is draining them.
///
/// The outermost call runs every op, its own and those queued meanwhile, in order; a call made
/// while it runs (from an effect, a callback, a DOM event) only queues its ops and returns.
#[derive(Debug)]
pub(crate) struct Queue<Op> {
    ops: RefCell<VecDeque<Op>>,
    draining: Cell<bool>,
}

impl<Op> Default for Queue<Op> {
    fn default() -> Self {
        Self {
            ops: RefCell::new(VecDeque::new()),
            draining: Cell::new(false),
        }
    }
}

impl<Op> Queue<Op> {
    /// Queues `ops` and, unless a call is already draining, runs every queued op with `step`.
    ///
    /// Every error after the first goes to `spill`, so none is lost.
    ///
    /// # Errors
    ///
    /// The first error a `step` returned; the ops after it still run. A call that only queued
    /// returns `Ok`: its ops' errors go to the draining call.
    pub(crate) fn run<E>(
        &self,
        ops: impl IntoIterator<Item = Op>,
        mut step: impl FnMut(Op) -> Result<(), E>,
        mut spill: impl FnMut(E),
    ) -> Result<(), E> {
        self.ops.borrow_mut().extend(ops);
        if self.draining.replace(true) {
            return Ok(());
        }
        let _drain = Drain(self);
        let mut first = Ok(());
        while let Some(op) = self.pop() {
            match step(op) {
                Ok(()) => {}
                Err(error) if first.is_ok() => first = Err(error),
                Err(error) => spill(error),
            }
        }
        first
    }

    /// Drops the queued ops `stale` matches, before they run.
    pub(crate) fn discard(&self, stale: impl Fn(&Op) -> bool) {
        self.ops.borrow_mut().retain(|op| !stale(op));
    }

    fn pop(&self) -> Option<Op> {
        self.ops.borrow_mut().pop_front()
    }
}

/// Ends a drain, a panicking one included: the queue is emptied and accepts a new drain.
struct Drain<'a, Op>(&'a Queue<Op>);

impl<Op> Drop for Drain<'_, Op> {
    fn drop(&mut self) {
        self.0.ops.borrow_mut().clear();
        self.0.draining.set(false);
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
