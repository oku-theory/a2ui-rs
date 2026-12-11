//! The errors of the renderer: a node change the table cannot apply.

use std::fmt;

use snafu::{Backtrace, ErrorCompat, Snafu};

/// What went wrong, for a caller that reacts to the kind rather than the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// A change named a node the table does not hold: never created, or already destroyed.
    UnknownNode,
    /// A `Created` change named a node the table already holds.
    DuplicateNode,
    /// A change named a node the processor does not hold, and no later change destroys it.
    MissingNode,
    /// A kind of node change this renderer does not know, from a newer runtime.
    UnsupportedChange,
}

/// A node change the renderer could not apply; its kind is [`Error::kind`].
///
/// The message names node ids only, never a surface id or any other agent-sent text.
#[derive(Debug)]
pub struct Error {
    inner: Inner,
}

#[derive(Debug, Snafu)]
#[snafu(visibility(pub(crate)))]
pub(crate) enum Inner {
    #[snafu(display("node {node} is not in the table"))]
    Unknown { node: u64, backtrace: Backtrace },
    #[snafu(display("node {node} is already in the table"))]
    Duplicate { node: u64, backtrace: Backtrace },
    #[snafu(display("node {node} changed but the processor does not hold it"))]
    Missing { node: u64, backtrace: Backtrace },
    #[snafu(display("a node change of a kind this renderer does not know"))]
    Unsupported { backtrace: Backtrace },
}

impl From<Inner> for Error {
    fn from(inner: Inner) -> Self {
        Self { inner }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.inner, f)
    }
}

impl std::error::Error for Error {}

impl ErrorCompat for Error {
    fn backtrace(&self) -> Option<&Backtrace> {
        ErrorCompat::backtrace(&self.inner)
    }
}

impl Error {
    /// What went wrong.
    pub fn kind(&self) -> ErrorKind {
        match self.inner {
            Inner::Unknown { .. } => ErrorKind::UnknownNode,
            Inner::Duplicate { .. } => ErrorKind::DuplicateNode,
            Inner::Missing { .. } => ErrorKind::MissingNode,
            Inner::Unsupported { .. } => ErrorKind::UnsupportedChange,
        }
    }
}
