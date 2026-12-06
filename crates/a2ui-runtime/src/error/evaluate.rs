//! Why evaluating a binding or calling a function fails, boxed in one variant of `Error`.

use std::fmt;

use super::{Category, Error, ErrorCode};
use crate::quoted::Quoted;

/// A function or binding that cannot be evaluated.
#[derive(Debug)]
pub(crate) enum EvalFailure {
    /// An implementation bound to a name its catalog does not declare.
    UndeclaredFunction { catalog: Quoted, name: Quoted },
    /// A call from the renderer to an `agentOnly` function.
    RendererForbidden { name: Quoted },
    /// A call to a function that needs a user activation the scope does not hold.
    ActivationRequired { name: Quoted },
    /// A function with no implementation, called where nothing can route it to the agent.
    NotRouted { name: Quoted },
    /// Resolved arguments of a declared function that break its argument schema.
    ArgsInvalid { name: Quoted, violation: Quoted },
    /// A data model write from a binding, which only an action may make.
    WriteInBinding,
    /// An action event context entry holding a reserved `@` key no directive owns.
    ContextEntry { key: Quoted },
    /// A call to the agent that failed, as the agent or the renderer said so.
    Agent { code: Quoted, message: Quoted },
    /// An `@index` outside a template iteration.
    IndexOutsideTemplate,
    /// A value nested past the evaluation depth limit.
    Depth { limit: usize },
    /// An evaluation running more function calls and template parts than its budget.
    Steps { limit: usize },
    /// An interpolation whose text grows past its byte cap.
    Output { limit: usize },
    /// A catalog the surface does not support.
    UnsupportedCatalog { catalog: Quoted, surface: Quoted },
    /// An implementation refusing its arguments or input.
    Function { name: Quoted, reason: Quoted },
    /// A function that failed while running, reported without its own text.
    Execution,
    /// A regex pattern the A2UI dialect refuses.
    Regex { rule: &'static str, detail: Quoted },
    /// A local function that failed in an action step, reported with the text it failed with.
    LocalStep { cause: Box<Error> },
    /// A call whose catalog is not selected or not loaded, reported with the text it failed with.
    CatalogUnresolved { cause: Box<Error> },
}

impl EvalFailure {
    /// The conformance category of this failure.
    pub(crate) fn category(&self) -> Category {
        match self {
            Self::UndeclaredFunction { .. }
            | Self::UnsupportedCatalog { .. }
            | Self::CatalogUnresolved { .. } => Category::Catalog,
            Self::Depth { .. } | Self::Steps { .. } => Category::Recursion,
            Self::RendererForbidden { .. }
            | Self::ActivationRequired { .. }
            | Self::NotRouted { .. }
            | Self::ArgsInvalid { .. }
            | Self::WriteInBinding
            | Self::Agent { .. }
            | Self::ContextEntry { .. }
            | Self::IndexOutsideTemplate
            | Self::Function { .. }
            | Self::Output { .. }
            | Self::Execution
            | Self::LocalStep { .. }
            | Self::Regex { .. } => Category::Expression,
        }
    }

    /// The A2UI code a renderer reports for this failure.
    pub(crate) fn code(&self) -> ErrorCode {
        match self {
            Self::UndeclaredFunction { .. }
            | Self::UnsupportedCatalog { .. }
            | Self::CatalogUnresolved { .. } => ErrorCode::CatalogError,
            Self::Depth { .. } | Self::Steps { .. } => ErrorCode::RecursionLimitExceeded,
            Self::RendererForbidden { .. }
            | Self::ActivationRequired { .. }
            | Self::NotRouted { .. }
            | Self::ArgsInvalid { .. }
            | Self::WriteInBinding
            | Self::Agent { .. }
            | Self::ContextEntry { .. }
            | Self::IndexOutsideTemplate
            | Self::Function { .. }
            | Self::Output { .. }
            | Self::Regex { .. } => ErrorCode::ExpressionError,
            Self::Execution | Self::LocalStep { .. } => ErrorCode::ExecutionError,
        }
    }
}

impl fmt::Display for EvalFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UndeclaredFunction { catalog, name } => {
                write!(
                    f,
                    "Function '{name}' is not declared by catalog '{catalog}'"
                )
            }
            Self::RendererForbidden { name } => {
                write!(f, "Function '{name}' cannot be called by renderer")
            }
            Self::ActivationRequired { name } => {
                write!(f, "Function '{name}' requires user activation")
            }
            Self::NotRouted { name } => write!(
                f,
                "Function '{name}' has no renderer implementation and no agent route"
            ),
            Self::ArgsInvalid { name, violation } => {
                write!(f, "Validation failed for function '{name}': {violation}")
            }
            Self::WriteInBinding => {
                f.write_str("A data model write is only allowed from an action")
            }
            Self::Agent { code, message } => {
                write!(f, "Call to the agent failed ({code}): {message}")
            }
            Self::ContextEntry { key } => {
                write!(f, "Action event context entry '{key}' is invalid")
            }
            Self::IndexOutsideTemplate => f.write_str(
                "@index function can only be evaluated inside a collection template iteration \
                 scope.",
            ),
            Self::Depth { limit } => write!(f, "Evaluation nests deeper than {limit} levels"),
            Self::Steps { limit } => write!(f, "Evaluation takes more than {limit} steps"),
            Self::Output { limit } => write!(f, "Interpolated text exceeds {limit} bytes"),
            Self::UnsupportedCatalog { catalog, surface } => {
                write!(
                    f,
                    "Catalog '{catalog}' is not supported by surface '{surface}'."
                )
            }
            Self::Function { name, reason } => write!(f, "Function '{name}': {reason}"),
            Self::Execution => f.write_str("An error occurred during function execution."),
            Self::Regex { rule, detail } => write!(f, "{rule}: {detail}"),
            Self::LocalStep { cause } | Self::CatalogUnresolved { cause } => {
                fmt::Display::fmt(cause, f)
            }
        }
    }
}

#[cfg(test)]
#[path = "evaluate_tests.rs"]
mod tests;
