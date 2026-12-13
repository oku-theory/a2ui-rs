//! The errors of the renderer: a node change, a host call or a host setup that failed.

use std::fmt;

use a2ui_runtime::NodeId;
use snafu::{Backtrace, ErrorCompat, IntoError, Snafu};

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
    /// The host's processor is gone: its reactive owner was disposed.
    Disposed,
    /// A host was built with no `on_outbound`, so its messages to the agent would be dropped.
    MissingOutbound,
    /// A host was built natively with no clock: only the browser has a default one.
    MissingClock,
    /// A surface was mounted while an earlier mount of it is still alive.
    AlreadyMounted,
    /// The catalog or the basic functions could not be set up; the source says why.
    Setup,
    /// The browser refused to set the host's timer.
    Timer,
    /// The runtime refused a message or a call, or reported an error; the source is its error,
    /// also sent to the agent as an `error` message.
    Runtime,
    /// A renderer could not render its node; the source, when any, is the renderer's error.
    Render,
    /// A resolved node's component type has no renderer in the host's registry.
    NoRenderer,
    /// A node state this renderer does not know, from a newer runtime.
    UnsupportedState,
    /// The page has no `<head>`, or the browser refused the structural `<style>` element.
    Style,
}

/// A failed node change, host call or host setup; its kind is [`Error::kind`].
///
/// The message names node ids only, never a surface id or any other agent-sent text.
#[derive(Debug)]
pub struct Error {
    inner: Box<Inner>,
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
    #[snafu(display("the host's processor was disposed"))]
    Disposed { backtrace: Backtrace },
    #[snafu(display("a host needs an `on_outbound` callback"))]
    MissingOutbound { backtrace: Backtrace },
    #[snafu(display("a host built outside a browser needs a clock"))]
    MissingClock { backtrace: Backtrace },
    #[snafu(display("the surface is already mounted"))]
    AlreadyMounted { backtrace: Backtrace },
    #[snafu(display("the browser refused to set the host's timer"))]
    Timer { backtrace: Backtrace },
    #[snafu(display("the runtime reported an error"))]
    Runtime {
        source: a2ui_runtime::Error,
        backtrace: Backtrace,
    },
    #[snafu(display("the host could not be set up"))]
    Setup {
        source: a2ui_runtime::Error,
        backtrace: Backtrace,
    },
    #[snafu(display("a renderer could not render node {node}"))]
    Render {
        node: u64,
        source: RenderSource,
        backtrace: Backtrace,
    },
    #[snafu(display("node {node} has a component type with no renderer"))]
    NoRenderer { node: u64, backtrace: Backtrace },
    #[snafu(display("node {node} is in a state this renderer does not know"))]
    UnsupportedState { node: u64, backtrace: Backtrace },
    #[snafu(display("the browser refused the structural style element"))]
    Style { backtrace: Backtrace },
}

/// What a renderer reports when it cannot render its node.
pub(crate) type RenderSource = Box<dyn std::error::Error + Send + Sync + 'static>;

impl From<Inner> for Error {
    fn from(inner: Inner) -> Self {
        Self {
            inner: Box::new(inner),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.inner, f)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        std::error::Error::source(&self.inner)
    }
}

impl ErrorCompat for Error {
    fn backtrace(&self) -> Option<&Backtrace> {
        ErrorCompat::backtrace(&self.inner)
    }
}

impl Error {
    /// The error a renderer returns for node `node` when it cannot render it, from `source`.
    ///
    /// The host shows the node's hidden `render-error` fallback and reports the error to
    /// `on_error`. `source` should not carry agent-sent text: hosts log what they report.
    pub fn render(node: NodeId, source: impl Into<RenderSource>) -> Self {
        RenderSnafu { node: node.get() }
            .into_error(source.into())
            .into()
    }

    /// The runtime's error, when the kind is [`ErrorKind::Runtime`] or [`ErrorKind::Setup`].
    pub fn runtime(&self) -> Option<&a2ui_runtime::Error> {
        match &*self.inner {
            Inner::Runtime { source, .. } | Inner::Setup { source, .. } => Some(source),
            _ => None,
        }
    }

    /// What went wrong.
    pub fn kind(&self) -> ErrorKind {
        match *self.inner {
            Inner::Unknown { .. } => ErrorKind::UnknownNode,
            Inner::Duplicate { .. } => ErrorKind::DuplicateNode,
            Inner::Missing { .. } => ErrorKind::MissingNode,
            Inner::Unsupported { .. } => ErrorKind::UnsupportedChange,
            Inner::Disposed { .. } => ErrorKind::Disposed,
            Inner::MissingOutbound { .. } => ErrorKind::MissingOutbound,
            Inner::MissingClock { .. } => ErrorKind::MissingClock,
            Inner::AlreadyMounted { .. } => ErrorKind::AlreadyMounted,
            Inner::Setup { .. } => ErrorKind::Setup,
            Inner::Timer { .. } => ErrorKind::Timer,
            Inner::Runtime { .. } => ErrorKind::Runtime,
            Inner::Render { .. } => ErrorKind::Render,
            Inner::NoRenderer { .. } => ErrorKind::NoRenderer,
            Inner::UnsupportedState { .. } => ErrorKind::UnsupportedState,
            Inner::Style { .. } => ErrorKind::Style,
        }
    }
}
