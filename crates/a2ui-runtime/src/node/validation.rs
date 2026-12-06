//! The outcome of a node's checks.

use serde_json::Value;

use crate::coerce;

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

impl CheckResult {
    /// What a rule's condition gave, `message` being the rule's own.
    ///
    /// An object with a boolean `valid` is read as given: its `code` and `severity` stand (the
    /// severity defaults to `Error`), and the rule's message wins over the object's own, which
    /// stays when the rule has none (`test_validation_result_multiple_rules_preserve_order`
    /// demands it). Any other value counts as the boolean it coerces to, and a failure then
    /// carries the rule's message.
    pub(super) fn read(value: &Value, message: Option<&str>) -> Self {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let given = value.get("valid").and_then(Value::as_bool);
        match (value.is_object(), given) {
            (true, Some(valid)) => Self {
                valid,
                code: text("code"),
                message: message.map(str::to_owned).or_else(|| text("message")),
                severity: match value.get("severity").and_then(Value::as_str) {
                    Some("warning") => Severity::Warning,
                    Some("info") => Severity::Info,
                    _ => Severity::Error,
                },
            },
            _ => Self {
                valid: coerce::boolean(value),
                code: None,
                message: message.map(str::to_owned),
                severity: Severity::Error,
            },
        }
    }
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

impl Validation {
    /// The validation whose failed checks are `results`, in order.
    pub(super) fn of(results: Vec<CheckResult>) -> Self {
        let blocking = || results.iter().filter(|r| r.severity == Severity::Error);
        Self {
            is_valid: blocking().next().is_none(),
            errors: blocking().filter_map(|r| r.message.clone()).collect(),
            result: results.first().cloned(),
            results,
        }
    }
}
