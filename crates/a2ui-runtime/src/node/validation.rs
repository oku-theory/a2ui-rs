//! The outcome of a node's checks.

/// How serious a failed check is.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// The node is invalid.
    Error,
    /// The node is valid; the host may warn.
    Warning,
    /// The node is valid; the host may inform.
    Info,
}

/// What one check of a node gave.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckResult {
    /// Whether the check passed.
    pub valid: bool,
    /// A machine-readable name for the failure, when the check gave one.
    pub code: Option<String>,
    /// The text to show when the check failed.
    pub message: Option<String>,
    /// How serious a failure is.
    pub severity: Severity,
}

/// The checks of a node, run together.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Validation {
    /// Whether no check of severity [`Severity::Error`] failed.
    pub is_valid: bool,
    /// The messages of the failed `Error` checks, in order.
    pub errors: Vec<String>,
    /// Every failed check, in order.
    pub results: Vec<CheckResult>,
    /// The first failed check, if any.
    pub result: Option<CheckResult>,
}
