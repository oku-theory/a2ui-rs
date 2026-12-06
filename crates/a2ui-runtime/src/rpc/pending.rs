//! The calls waiting for the agent, shared and cached for bindings, and the router over them.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::{CallFailure, CallKey};
use crate::error::{Error, ProcessFailure};
use crate::evaluate::{AgentRequest, Mode, Routed, Router};
use crate::message::RendererMessage;

/// The longest call id prefix, in characters.
const MAX_PREFIX_CHARS: usize = 32;

/// A call sent to the agent that no answer has settled.
#[derive(Debug)]
struct Flight {
    surface: String,
    /// The key a reactive call shares and caches under; an imperative call has none.
    key: Option<CallKey>,
    /// The time, in milliseconds, past which the call expires; none for a call that never does.
    deadline_ms: Option<u64>,
}

/// Every call a processor has sent and not settled, plus the answers bindings reuse.
///
/// Reactive calls (bindings) on one surface with the same key share one request and reuse its
/// settled answer; imperative calls (actions) never do.
#[derive(Debug)]
pub(crate) struct PendingCalls {
    max_pending: usize,
    prefix: String,
    routing: bool,
    disposed: bool,
    default_timeout_ms: Option<u64>,
    now_ms: u64,
    counter: u64,
    in_flight: BTreeMap<String, Flight>,
    shared: BTreeMap<(String, CallKey), String>,
    /// Settled answers, each with the order it settled in.
    cache: BTreeMap<(String, CallKey), (u64, Result<Value, CallFailure>)>,
    settled: u64,
}

impl PendingCalls {
    /// No calls, ids `a2ui-1`, `a2ui-2`…, at most `max_pending` calls in flight.
    pub(crate) fn new(max_pending: usize) -> Self {
        Self {
            max_pending,
            prefix: "a2ui".to_owned(),
            routing: true,
            disposed: false,
            default_timeout_ms: None,
            now_ms: 0,
            counter: 1,
            in_flight: BTreeMap::new(),
            shared: BTreeMap::new(),
            cache: BTreeMap::new(),
            settled: 0,
        }
    }

    /// These calls with ids `<prefix>-<n>`.
    ///
    /// # Errors
    ///
    /// A prefix that is empty, over 32 characters or outside `[A-Za-z0-9_.-]`.
    pub(crate) fn with_prefix(self, prefix: &str) -> Result<Self, Error> {
        let valid = !prefix.is_empty()
            && prefix.chars().count() <= MAX_PREFIX_CHARS
            && prefix
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
        if !valid {
            return Err(ProcessFailure::InvalidCallIdPrefix.into());
        }
        Ok(Self {
            prefix: prefix.to_owned(),
            ..self
        })
    }

    /// These calls sending to the agent when `routing`, else failing each with `NO_LISTENER`.
    pub(crate) fn with_routing(self, routing: bool) -> Self {
        Self { routing, ..self }
    }

    /// These calls holding at most `max_pending` calls in flight.
    pub(crate) fn with_max_pending(self, max_pending: usize) -> Self {
        Self {
            max_pending,
            ..self
        }
    }

    /// Refuses every call from now on with `DISPOSED`, and forgets every answer kept.
    pub(crate) fn dispose(&mut self) {
        self.disposed = true;
        self.shared.clear();
        self.cache.clear();
    }

    /// Drops the settled answers kept for `surface`.
    pub(crate) fn forget_answers(&mut self, surface: &str) {
        self.cache.retain(|(owner, _), _| owner != surface);
    }

    /// Why no call can be sent now: the calls were disposed, or nothing listens for them.
    pub(crate) fn unavailable(&self) -> Option<CallFailure> {
        if self.disposed {
            Some(CallFailure::new(
                CallFailure::DISPOSED,
                "The renderer was disposed",
            ))
        } else if !self.routing {
            Some(CallFailure::new(
                CallFailure::NO_LISTENER,
                "No agent to send to",
            ))
        } else {
            None
        }
    }

    /// These calls expiring `timeout_ms` after they are sent, unless the host says otherwise.
    pub(crate) fn with_default_timeout_ms(self, timeout_ms: Option<u64>) -> Self {
        Self {
            default_timeout_ms: timeout_ms,
            ..self
        }
    }

    /// Tells these calls the time, in milliseconds, that the deadlines of new calls count from.
    pub(crate) fn at(&mut self, now_ms: u64) {
        self.now_ms = now_ms;
    }

    /// The deadline of a call sent now that expires after `timeout_ms`, else the default.
    pub(crate) fn deadline(&self, timeout_ms: Option<u64>) -> Option<u64> {
        timeout_ms
            .or(self.default_timeout_ms)
            .map(|timeout| self.now_ms.saturating_add(timeout))
    }

    /// A router sending `surface`'s calls into `out`.
    pub(crate) fn router<'a>(
        &'a mut self,
        surface: &'a str,
        out: &'a mut Vec<RendererMessage>,
    ) -> SurfaceRouter<'a> {
        SurfaceRouter {
            calls: self,
            surface,
            out,
            waits: Vec::new(),
            sent: Vec::new(),
            forgetting: false,
        }
    }

    /// A router that only records the calls `surface` wants, changing nothing.
    ///
    /// It answers as [`PendingCalls::router`] would, `Pending` for a call it records, and does
    /// not touch the cache or the calls in flight; [`PendingCalls::send`] sends what it recorded.
    pub(crate) fn recorder<'a>(&'a self, surface: &'a str) -> Recorder<'a> {
        Recorder {
            calls: self,
            surface,
            wanted: Vec::new(),
            keeping: false,
        }
    }

    /// The key of the shared call in flight under `id`; `None` for an imperative call or an id no
    /// call holds.
    pub(crate) fn key_of(&self, id: &str) -> Option<CallKey> {
        self.in_flight.get(id)?.key.clone()
    }

    /// Sends each of `wanted`, as the router that recorded them would have, its messages into `out`.
    ///
    /// A call another recorded call or a call in flight already shares is joined, and a cached
    /// failure is dropped so the call goes out again: these are bindings read for the first time.
    pub(crate) fn send(
        &mut self,
        surface: &str,
        wanted: Vec<(CallKey, AgentRequest)>,
        out: &mut Vec<RendererMessage>,
    ) {
        let mut router = self.router(surface, out).forgetting_failures();
        for (_, request) in wanted {
            let routed = router.agent_call(request, Mode::Reactive);
            // The recorder applied the gates the router applies, so a call it recorded goes out.
            debug_assert!(
                !matches!(routed, Routed::Failed { .. }),
                "a recorded call failed when sent: the recorder and the router disagree"
            );
        }
    }

    /// Whether a call in flight holds `id`.
    pub(crate) fn holds(&self, id: &str) -> bool {
        self.in_flight.contains_key(id)
    }

    /// Holds `id`, a call the host sends itself, in flight on `surface` until `deadline_ms`.
    ///
    /// The caller checks [`PendingCalls::holds`] first: a call in flight keeps its id.
    ///
    /// # Errors
    ///
    /// A `StateLimit` error past the pending cap.
    pub(crate) fn register(
        &mut self,
        id: &str,
        surface: &str,
        deadline_ms: Option<u64>,
    ) -> Result<(), Error> {
        self.check_capacity()?;
        self.in_flight.insert(
            id.to_owned(),
            Flight {
                surface: surface.to_owned(),
                key: None,
                deadline_ms,
            },
        );
        Ok(())
    }

    /// Ends call `id` with `result`, caching it when a binding shared the call.
    ///
    /// A cached failure is returned as already reported until [`PendingCalls::forget_surface`]
    /// drops it. Only a settled call is cached: [`PendingCalls::end`] caches nothing.
    ///
    /// Gives the surface the call belongs to, or `None` when no call in flight holds `id`.
    pub(crate) fn settle(
        &mut self,
        id: &str,
        result: Result<Value, CallFailure>,
    ) -> Option<String> {
        let Flight { surface, key, .. } = self.in_flight.remove(id)?;
        if let Some(key) = key {
            let slot = (surface.clone(), key);
            self.shared.remove(&slot);
            self.evict_for(&slot);
            self.settled += 1;
            self.cache.insert(slot, (self.settled, result));
        }
        Some(surface)
    }

    /// Ends call `id` without an answer: its slot is freed and nothing is cached.
    ///
    /// A binding that asks again sends a new call. Gives the surface the call belonged to, or
    /// `None` when no call in flight holds `id`.
    pub(crate) fn end(&mut self, id: &str) -> Option<String> {
        let Flight { surface, key, .. } = self.in_flight.remove(id)?;
        if let Some(key) = key {
            self.shared.remove(&(surface.clone(), key));
        }
        Some(surface)
    }

    /// The ids of the calls whose deadline is `now_ms` or earlier.
    pub(crate) fn expired(&self, now_ms: u64) -> Vec<String> {
        self.in_flight
            .iter()
            .filter(|(_, flight)| {
                flight
                    .deadline_ms
                    .is_some_and(|deadline| deadline <= now_ms)
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// The earliest deadline of a call in flight.
    pub(crate) fn next_deadline(&self) -> Option<u64> {
        self.in_flight
            .values()
            .filter_map(|flight| flight.deadline_ms)
            .min()
    }

    /// The ids of every call in flight, each with its surface.
    pub(crate) fn all(&self) -> Vec<(String, String)> {
        self.in_flight
            .iter()
            .map(|(id, flight)| (id.clone(), flight.surface.clone()))
            .collect()
    }

    /// The ids of the calls in flight on `surface`.
    pub(crate) fn on_surface(&self, surface: &str) -> Vec<String> {
        self.in_flight
            .iter()
            .filter(|(_, flight)| flight.surface == surface)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Drops everything held for `surface`, giving the ids of the calls it ends.
    pub(crate) fn forget_surface(&mut self, surface: &str) -> Vec<String> {
        self.shared.retain(|(owner, _), _| owner != surface);
        self.forget_answers(surface);
        let ended: Vec<String> = self
            .in_flight
            .iter()
            .filter(|(_, flight)| flight.surface == surface)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ended {
            self.in_flight.remove(id);
        }
        ended
    }

    /// How many calls wait for an answer.
    #[cfg(test)]
    pub(crate) fn in_flight(&self) -> usize {
        self.in_flight.len()
    }

    /// Makes room in the cache for `slot` by dropping the answer that settled first.
    fn evict_for(&mut self, slot: &(String, CallKey)) {
        if self.cache.len() < self.max_pending || self.cache.contains_key(slot) {
            return;
        }
        let oldest = self
            .cache
            .iter()
            .min_by_key(|(_, (order, _))| *order)
            .map(|(key, _)| key.clone());
        if let Some(oldest) = oldest {
            self.cache.remove(&oldest);
        }
    }

    /// An error when another call would pass the cap on calls in flight.
    fn check_capacity(&self) -> Result<(), Error> {
        if self.in_flight.len() >= self.max_pending {
            return Err(ProcessFailure::StateLimit {
                what: "pending calls",
                limit: self.max_pending,
            }
            .into());
        }
        Ok(())
    }

    /// The next id no call in flight holds.
    fn next_id(&mut self) -> String {
        loop {
            let id = format!("{}-{}", self.prefix, self.counter);
            self.counter = self.counter.wrapping_add(1);
            if !self.in_flight.contains_key(&id) {
                return id;
            }
        }
    }
}

/// The [`Router`] of one surface: sends its calls, shares and reuses its bindings' answers.
pub(crate) struct SurfaceRouter<'a> {
    calls: &'a mut PendingCalls,
    surface: &'a str,
    out: &'a mut Vec<RendererMessage>,
    /// The ids of the calls the requests this router answered wait for, in order.
    waits: Vec<String>,
    /// The ids of the calls this router sent, as opposed to joined.
    sent: Vec<String>,
    /// Whether a failed answer in the cache is dropped, so the call is sent again.
    forgetting: bool,
}

impl SurfaceRouter<'_> {
    /// This router dropping the cached failure of each call it is asked for, and sending it anew.
    pub(crate) fn forgetting_failures(self) -> Self {
        Self {
            forgetting: true,
            ..self
        }
    }

    /// The ids of the calls the requests answered `Pending` wait for.
    pub(crate) fn into_waits(self) -> Vec<String> {
        self.waits
    }

    /// The ids of the calls this router sent itself.
    pub(crate) fn sent(&self) -> &[String] {
        &self.sent
    }

    /// Sends `request` as a new call, shared under `key` when a binding made it.
    fn send(&mut self, request: AgentRequest, key: Option<CallKey>) -> Routed {
        if let Err(error) = self.calls.check_capacity() {
            return Routed::Failed {
                error,
                reported: false,
            };
        }
        let id = self.calls.next_id();
        let mut call = Map::new();
        call.insert("@call".to_owned(), json!(request.name));
        call.insert("catalogId".to_owned(), json!(request.catalog_id));
        call.insert("args".to_owned(), Value::Object(request.args));
        self.out.push(RendererMessage::call_agent_function(
            self.surface,
            &id,
            &call,
        ));
        if let Some(key) = &key {
            self.calls
                .shared
                .insert((self.surface.to_owned(), key.clone()), id.clone());
        }
        let deadline_ms = self.calls.deadline(None);
        self.waits.push(id.clone());
        self.sent.push(id.clone());
        self.calls.in_flight.insert(
            id,
            Flight {
                surface: self.surface.to_owned(),
                key,
                deadline_ms,
            },
        );
        Routed::Pending
    }
}

impl Router for SurfaceRouter<'_> {
    fn agent_call(&mut self, request: AgentRequest, mode: Mode) -> Routed {
        if let Some(failure) = self.calls.unavailable() {
            let naming = CallFailure::new(
                failure.code(),
                &format!("{} for function '{}'", failure.message(), request.name),
            );
            return Routed::Failed {
                error: naming.error(),
                reported: false,
            };
        }
        if mode == Mode::Imperative {
            return self.send(request, None);
        }
        let slot = (self.surface.to_owned(), CallKey::of(&request));
        if self.forgetting
            && self
                .calls
                .cache
                .get(&slot)
                .is_some_and(|(_, result)| result.is_err())
        {
            self.calls.cache.remove(&slot);
        }
        if let Some(settled) = self.calls.cache.get(&slot) {
            return match &settled.1 {
                Ok(value) => Routed::Value(value.clone()),
                Err(failure) => Routed::Failed {
                    error: failure.error(),
                    reported: true,
                },
            };
        }
        if let Some(id) = self.calls.shared.get(&slot) {
            if !self.waits.contains(id) {
                self.waits.push(id.clone());
            }
            return Routed::Pending;
        }
        self.send(request, Some(slot.1))
    }
}

/// The [`Router`] of one surface that records the calls it would send, changing nothing.
///
/// A recorded call counts against the cap on calls in flight, and one wanted twice is recorded
/// once, so what [`PendingCalls::send`] sends later is what a real router would have sent.
///
/// It treats every call as [`Mode::Reactive`], ignoring the mode it is given: [`SurfaceRouter`]
/// sends an imperative call uncached and unshared, so a caller that asks for one here would see
/// it deduplicated. Node bindings only ever ask reactively.
pub(crate) struct Recorder<'a> {
    calls: &'a PendingCalls,
    surface: &'a str,
    wanted: Vec<(CallKey, AgentRequest)>,
    /// Whether a cached failure stays the answer, as on a re-read binding, not a call to send again.
    keeping: bool,
}

impl Recorder<'_> {
    /// This recorder answering a cached failure with that failure, already reported.
    pub(crate) fn keeping_failures(self) -> Self {
        Self {
            keeping: true,
            ..self
        }
    }

    /// The calls recorded so far, in the order they were asked for.
    pub(crate) fn into_wanted(self) -> Vec<(CallKey, AgentRequest)> {
        self.wanted
    }
}

impl Router for Recorder<'_> {
    fn agent_call(&mut self, request: AgentRequest, _: Mode) -> Routed {
        if let Some(failure) = self.calls.unavailable() {
            let naming = CallFailure::new(
                failure.code(),
                &format!("{} for function '{}'", failure.message(), request.name),
            );
            return Routed::Failed {
                error: naming.error(),
                reported: false,
            };
        }
        let key = CallKey::of(&request);
        let slot = (self.surface.to_owned(), key.clone());
        // A cached failure is dropped when the call is sent, so it counts as no answer here.
        match self.calls.cache.get(&slot) {
            Some((_, Ok(value))) => return Routed::Value(value.clone()),
            Some((_, Err(failure))) if self.keeping => {
                return Routed::Failed {
                    error: failure.error(),
                    reported: true,
                };
            }
            Some((_, Err(_))) | None => {}
        }
        if self.calls.shared.contains_key(&slot) || self.wanted.iter().any(|(held, _)| *held == key)
        {
            return Routed::Pending;
        }
        if self.calls.in_flight.len() + self.wanted.len() >= self.calls.max_pending {
            return Routed::Failed {
                error: ProcessFailure::StateLimit {
                    what: "pending calls",
                    limit: self.calls.max_pending,
                }
                .into(),
                reported: false,
            };
        }
        self.wanted.push((key, request));
        Routed::Pending
    }
}

#[cfg(test)]
#[path = "pending_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "pending_deadline_tests.rs"]
mod deadline_tests;
