//! The `measure_growth` action: the cost of processing a payload against its size.
//!
//! A case times `process_messages` on a payload written at two sizes, n and 4n, and holds the
//! larger run to at most `max_ratio` times the smaller. Timing depends on the machine, so a
//! normal run records the case as skipped ([`skip_reason`]); `just perf` runs it.

mod measure;
mod payload;

use std::sync::Arc;
use std::time::{Duration, Instant};

use a2ui_runtime::{FixedClock, MessageProcessor, ValidationRules};
use serde_json::Value;

use crate::case::Case;
use crate::handlers::catalogs;
use crate::keys::{assert_case_keys, assert_known_keys};

/// The environment variable that turns the timing cases on, as upstream's Swift harness has it.
pub const TIMING_ENV: &str = "A2UI_RUN_TIMING";

/// Why a normal run does not time a case.
const UNTIMED: &str = "timing: run by `just perf`";

/// The keys of a case. `chunk_size` (upstream's `parse_chunk`) is out of scope: a case using it
/// fails loudly here.
const CASE_KEYS: [&str; 7] = [
    "protocolVersion",
    "catalogPaths",
    "args",
    "operation",
    "payload",
    "sizes",
    "max_ratio",
];

/// Why `case` is recorded as skipped, or `None` when it runs.
///
/// A `measure_growth` case runs only when `timing` holds (`A2UI_RUN_TIMING=1`).
pub fn skip_reason(case: &Case, timing: bool) -> Option<&'static str> {
    (case.action == "measure_growth" && !timing).then_some(UNTIMED)
}

/// Whether the environment asks for the timing cases.
pub fn timing_enabled() -> bool {
    std::env::var(TIMING_ENV).is_ok_and(|value| value == "1")
}

/// Runs a `measure_growth` case: the payload at both sizes, timed as the guide describes.
pub fn run(case: &Case) -> Result<(), String> {
    let at = case.at();
    let spec = Spec::read(case, &at)?;
    let measured = measure::medians(|large| {
        let batch = if large { &spec.large } else { &spec.small };
        time_once(case, batch, spec.rules, &at)
    })?;
    measure::within(&measured, spec.max_ratio, &at)
}

/// The case's decoded payloads, rules and limit.
#[derive(Debug)]
struct Spec {
    small: Value,
    large: Value,
    rules: ValidationRules,
    max_ratio: f64,
}

impl Spec {
    fn read(case: &Case, at: &str) -> Result<Self, String> {
        assert_case_keys(case, &CASE_KEYS)?;
        match case.get("operation").and_then(Value::as_str) {
            Some("process_messages") => {}
            other => return Err(format!("{at}: `operation` {other:?} is not implemented")),
        }
        let sizes = case
            .get("sizes")
            .and_then(Value::as_array)
            .and_then(|sizes| match sizes.as_slice() {
                [small, large] => Some((small.as_u64()?, large.as_u64()?)),
                _ => None,
            })
            .filter(|(small, large)| 0 < *small && small < large)
            .ok_or_else(|| format!("{at}: `sizes` must be two positive sizes, smaller first"))?;
        let max_ratio = case
            .get("max_ratio")
            .and_then(Value::as_f64)
            .filter(|ratio| *ratio > 1.0)
            .ok_or_else(|| format!("{at}: `max_ratio` must be a number above 1"))?;
        let template = case
            .get("payload")
            .ok_or_else(|| format!("{at}: `payload` is missing"))?;
        Ok(Self {
            small: decode(template, sizes.0, at)?,
            large: decode(template, sizes.1, at)?,
            rules: rules(case, at)?,
            max_ratio,
        })
    }
}

/// The messages of `template` written at size `n`, decoded before any timing starts.
fn decode(template: &Value, n: u64, at: &str) -> Result<Value, String> {
    let text = payload::expand(template, n, at)?;
    serde_json::from_str(&text).map_err(|err| format!("{at}: the payload at size {n}: {err}"))
}

/// The rules of `args.validation_config`.
///
/// `none` is a processor with no graph checks beyond the cycle and depth limits, which every
/// processor keeps (permissive). `relaxed` checks the graph a batch leaves behind while allowing
/// orphans, dangling references and a missing root.
fn rules(case: &Case, at: &str) -> Result<ValidationRules, String> {
    let args = case
        .get("args")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{at}: `args` must be a mapping"))?;
    assert_known_keys(args, &["validation_config"], &format!("{at} args"))?;
    match args.get("validation_config").and_then(Value::as_str) {
        Some("none") => Ok(ValidationRules::permissive()),
        Some("relaxed") => Ok(ValidationRules::strict()
            .allow_orphan_components(true)
            .allow_dangling_references(true)
            .allow_missing_root(true)),
        other => Err(format!(
            "{at}: `args.validation_config` must be none or relaxed, got {other:?}"
        )),
    }
}

/// The time one new processor takes to handle `batch`.
///
/// The catalogs are built before the timer; the processor's construction is timed on purpose,
/// as upstream's README has each timed run create one.
fn time_once(
    case: &Case,
    batch: &Value,
    rules: ValidationRules,
    at: &str,
) -> Result<Duration, String> {
    let loaded = catalogs::load(case)?;
    let started = Instant::now();
    let mut processor =
        MessageProcessor::new(loaded.set, Arc::new(FixedClock::default())).with_rules(rules);
    processor
        .handle_batch(batch)
        .map_err(|err| format!("{at}: the payload was refused: {err}"))?;
    Ok(started.elapsed())
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
