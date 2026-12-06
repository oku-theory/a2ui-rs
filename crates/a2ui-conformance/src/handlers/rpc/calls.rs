//! A call the renderer makes of the agent: sent, answered, timed out, cancelled or refused.

use std::ops::Range;
use std::sync::Arc;

use a2ui_runtime::{CallFailure, FixedClock, MessageProcessor, Outcome, RendererMessage, Settled};
use serde_json::{Map, Value, json};

use super::{CLOCK_MS, agent_message, expectations, flag, is_quiet, mapping, sent, string};
use crate::case::Case;
use crate::compare::json_eq;
use crate::handlers::harness;
use crate::keys::assert_known_keys;

const EXPECT_KEYS: [&str; 4] = [
    "correlatedCallId",
    "result",
    "inFlightError",
    "lateResponseIgnored",
];

const CALL_KEYS: [&str; 4] = ["surfaceId", "functionCallId", "timeoutMs", "callFunction"];

/// The catalog the surface of a call uses.
const BASIC: &str = "basic";

/// Makes the case's `outboundCall` and brings it to its end.
///
/// The call goes through `call_agent` on a processor whose clock is fixed. Then, in order:
/// `secondOutboundCall` is made (a duplicate id is refused: it ends as `DUPLICATE` here, and the
/// call in flight is not settled), `inboundResponse` is
/// handled, a call with `timeoutMs` and no answer has the clock moved to its deadline, and
/// `afterCall` is `cancel` (the surface's calls) or `dispose` (then the call is made again,
/// which settles `DISPOSED`). `lateInboundResponse` arrives last and must change nothing.
/// `outboundListener: false` turns agent routing off. `expect.correlatedCallId` and
/// `expect.result` describe the call that was answered; `expectError.code` is the code of the
/// last call that failed and `expect.inFlightError.code` that of the call a dispose ended.
pub fn run(case: &Case, args: &Map<String, Value>, at: &str) -> Result<(), String> {
    let expect = expectations(case, &EXPECT_KEYS, at)?;
    let call = Call::read(args, "outboundCall", at)?;
    let clock = Arc::new(FixedClock::new(CLOCK_MS));
    let listener = flag(args, "outboundListener", true, at)?;
    let basic = harness::catalog(BASIC, &[], at)?;
    let registry = harness::basic_registry(at)?;
    let mut processor =
        harness::processor(vec![basic], registry, clock.clone(), at)?.with_agent_routing(listener);
    harness::create_surface(&mut processor, (&call.surface, BASIC, &json!({})), at)?;
    let mut run = Run::default();
    run.call(&mut processor, &call, at)?;
    if let Some(second) = args.get("secondOutboundCall") {
        let second = Call::of(mapping(second, "secondOutboundCall", at)?, at)?;
        run.call(&mut processor, &second, at)?;
    }
    if let Some(answer) = args.get("inboundResponse") {
        run.take(answer_with(&mut processor, answer, at)?, at)?;
    }
    if let Some(timeout) = call
        .timeout_ms
        .filter(|_| args.get("inboundResponse").is_none())
    {
        clock.advance(timeout);
        run.take(processor.expire(), at)?;
    }
    match args.get("afterCall") {
        None => {}
        Some(Value::String(after)) if after == "cancel" => {
            run.take(processor.cancel_surface_calls(&call.surface), at)?;
        }
        Some(Value::String(after)) if after == "dispose" => {
            run.in_flight = Some(run.take(processor.dispose(), at)?);
            run.call(&mut processor, &call, at)?;
        }
        Some(other) => {
            return Err(format!(
                "{at}: `afterCall` must be cancel or dispose: {other}"
            ));
        }
    }
    if let Some(late) = args.get("lateInboundResponse") {
        let outcome = answer_with(&mut processor, late, at)?;
        if !is_quiet(&outcome) {
            return Err(format!(
                "{at}: a late response changed the state of the calls"
            ));
        }
        run.late = true;
    }
    run.check(case, expect, at)
}

/// A call to send the agent.
struct Call {
    surface: String,
    id: String,
    timeout_ms: Option<u64>,
    function: Map<String, Value>,
}

impl Call {
    /// The call `args.<key>` describes.
    fn read(args: &Map<String, Value>, key: &str, at: &str) -> Result<Self, String> {
        let call = args
            .get(key)
            .ok_or_else(|| format!("{at}: `{key}` is missing"))?;
        Self::of(mapping(call, key, at)?, at)
    }

    /// The call `call` describes.
    fn of(call: &Map<String, Value>, at: &str) -> Result<Self, String> {
        assert_known_keys(call, &CALL_KEYS, &format!("{at} call"))?;
        let timeout_ms = match call.get("timeoutMs") {
            None => None,
            Some(value) => Some(
                value
                    .as_u64()
                    .ok_or_else(|| format!("{at}: `timeoutMs` must be a whole number: {value}"))?,
            ),
        };
        let function = call
            .get("callFunction")
            .ok_or_else(|| format!("{at}: `callFunction` is missing"))?;
        Ok(Self {
            surface: string(call, "surfaceId", at)?.to_owned(),
            id: string(call, "functionCallId", at)?.to_owned(),
            timeout_ms,
            function: mapping(function, "callFunction", at)?.clone(),
        })
    }
}

/// A call that ended, with its value or its failure's code and message.
struct Ended {
    function_call_id: String,
    result: Result<Value, (String, String)>,
}

impl From<Settled> for Ended {
    fn from(settled: Settled) -> Self {
        Self {
            function_call_id: settled.function_call_id,
            result: settled
                .result
                .map_err(|failure| (failure.code().to_owned(), failure.message().to_owned())),
        }
    }
}

/// What the calls of a case produced, in order.
#[derive(Default)]
struct Run {
    settled: Vec<Ended>,
    in_flight: Option<Range<usize>>,
    late: bool,
}

impl Run {
    /// Keeps what `outcome` settled, after checking what it sent; returns where it sits.
    fn take(&mut self, outcome: Outcome, at: &str) -> Result<Range<usize>, String> {
        sent(&outcome.outbound, at)?;
        let start = self.settled.len();
        self.settled
            .extend(outcome.settled.into_iter().map(Ended::from));
        Ok(start..self.settled.len())
    }

    /// Makes `call` on `processor`, keeping how it ended; returns where that sits.
    ///
    /// A call sent under the id of one in flight is refused, and ends as `DUPLICATE`.
    fn call(
        &mut self,
        processor: &mut MessageProcessor,
        call: &Call,
        at: &str,
    ) -> Result<Range<usize>, String> {
        match make(processor, call, at)? {
            Made::Outcome(outcome) => self.take(outcome, at),
            Made::Duplicate(message) => {
                let start = self.settled.len();
                self.settled.push(Ended {
                    function_call_id: call.id.clone(),
                    result: Err((CallFailure::DUPLICATE.to_owned(), message)),
                });
                Ok(start..self.settled.len())
            }
        }
    }

    /// Compares the calls that ended with the case's expectations.
    fn check(&self, case: &Case, expect: &Map<String, Value>, at: &str) -> Result<(), String> {
        let wanted_error = case.get("expectError");
        let last = self.settled.last();
        if let Some(error) = wanted_error {
            let error = mapping(error, "expectError", at)?;
            assert_known_keys(error, &["code"], &format!("{at} expectError"))?;
            check_code(last, error.get("code"), "expectError", at)?;
        }
        if let Some(error) = expect.get("inFlightError") {
            let error = mapping(error, "inFlightError", at)?;
            assert_known_keys(error, &["code"], &format!("{at} inFlightError"))?;
            let ended = self
                .in_flight
                .clone()
                .and_then(|range| self.settled.get(range.start));
            check_code(ended, error.get("code"), "inFlightError", at)?;
        }
        if let Some(range) = &self.in_flight
            && !range.is_empty()
            && !expect.contains_key("inFlightError")
        {
            return Err(format!(
                "{at}: dispose ended {} calls (CANCELLED): `expect.inFlightError` must name them",
                range.len()
            ));
        }
        match expect.get("lateResponseIgnored") {
            None => {}
            Some(Value::Bool(true)) if self.late => {}
            Some(other) => {
                return Err(format!(
                    "{at}: `lateResponseIgnored` is {other}, and a late response {}",
                    if self.late {
                        "arrived"
                    } else {
                        "never arrived"
                    }
                ));
            }
        }
        self.check_answer(expect, wanted_error.is_some(), at)
    }

    /// Compares `expect.correlatedCallId` and `expect.result` with the call that was answered.
    fn check_answer(
        &self,
        expect: &Map<String, Value>,
        errored: bool,
        at: &str,
    ) -> Result<(), String> {
        let Some(want) = expect.get("result") else {
            return match (errored, expect.contains_key("inFlightError")) {
                (false, false) => Err(format!("{at}: a case needs an `expect.result` or an error")),
                _ => Ok(()),
            };
        };
        let answered = self
            .settled
            .last()
            .ok_or_else(|| format!("{at}: no call ended, expected the result {want}"))?;
        let value = answered
            .result
            .as_ref()
            .map_err(|(code, message)| format!("{at}: the call failed with {code}: {message}"))?;
        if !json_eq(value, want) {
            return Err(format!("{at}: result is {value}, expected {want}"));
        }
        match expect.get("correlatedCallId") {
            None => Ok(()),
            Some(Value::String(id)) if *id == answered.function_call_id => Ok(()),
            Some(want) => Err(format!(
                "{at}: correlatedCallId is {}, expected {want}",
                answered.function_call_id
            )),
        }
    }
}

/// Compares the code of the failure `settled` ended with against `want`.
fn check_code(
    settled: Option<&Ended>,
    want: Option<&Value>,
    what: &str,
    at: &str,
) -> Result<(), String> {
    let want = want
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{at}: `{what}.code` must be a string"))?;
    match settled.map(|settled| &settled.result) {
        Some(Err((code, _))) if code == want => Ok(()),
        Some(Err((code, _))) => Err(format!("{at}: {what} is {code}, expected {want}")),
        Some(Ok(value)) => Err(format!(
            "{at}: {what}: the call returned {value}, expected {want}"
        )),
        None => Err(format!("{at}: {what}: no call ended, expected {want}")),
    }
}

/// How a call the case makes began.
enum Made {
    /// The call was sent, or ended at once.
    Outcome(Outcome),
    /// A call in flight holds the id; the text says so.
    Duplicate(String),
}

/// Makes `call` on `processor`, checking the message it sent the agent.
///
/// A call that stays in flight sends exactly one `callAgentFunction` carrying the call's surface,
/// id and function; a call refused at once sends nothing.
fn make(processor: &mut MessageProcessor, call: &Call, at: &str) -> Result<Made, String> {
    let outcome =
        match processor.call_agent(&call.surface, &call.id, &call.function, call.timeout_ms) {
            Ok(outcome) => outcome,
            Err(error) if error.is_duplicate_call_id() => {
                return Ok(Made::Duplicate(error.to_string()));
            }
            Err(error) => return Err(format!("{at}: call '{}' refused: {error}", call.id)),
        };
    let sent: Vec<Value> = outcome
        .outbound
        .iter()
        .map(RendererMessage::to_json)
        .collect();
    let wanted = json!({"version": "1.0", "callAgentFunction": {
        "surfaceId": call.surface,
        "functionCallId": call.id,
        "callFunction": call.function,
    }});
    match (outcome.settled.is_empty(), sent.as_slice()) {
        (true, [message]) if *message == wanted => {}
        (true, other) => {
            return Err(format!(
                "{at}: call '{}' sent {other:?}, expected {wanted}",
                call.id
            ));
        }
        (false, []) => {}
        (false, other) => {
            return Err(format!(
                "{at}: call '{}' ended at once yet sent {other:?}",
                call.id
            ));
        }
    }
    Ok(Made::Outcome(outcome))
}

/// Hands the agent message `message` to `processor`.
fn answer_with(
    processor: &mut MessageProcessor,
    message: &Value,
    at: &str,
) -> Result<Outcome, String> {
    let message = agent_message(message, at)?;
    processor
        .handle(&message)
        .map_err(|err| format!("{at}: the answer was refused: {err}"))
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
