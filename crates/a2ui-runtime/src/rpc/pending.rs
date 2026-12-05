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
        }
    }

    /// Holds `id`, a call the host sends itself, in flight on `surface`.
    ///
    /// # Errors
    ///
    /// [`CallFailure::DUPLICATE`] when a call in flight holds `id`;
    /// a `StateLimit` error past the pending cap.
    pub(crate) fn register(&mut self, id: &str, surface: &str) -> Result<(), Error> {
        if self.in_flight.contains_key(id) {
            return Err(CallFailure::new(CallFailure::DUPLICATE, "The call id is in use").error());
        }
        self.check_capacity()?;
        self.in_flight.insert(
            id.to_owned(),
            Flight {
                surface: surface.to_owned(),
                key: None,
            },
        );
        Ok(())
    }

    /// Ends call `id` with `result`, caching it when a binding shared the call.
    ///
    /// A cached failure is returned as already reported until [`PendingCalls::forget`] or
    /// [`PendingCalls::forget_surface`] drops it, so the processor must forget a timed-out or
    /// cancelled call it does not want kept.
    ///
    /// Gives the surface the call belongs to, or `None` when no call in flight holds `id`.
    pub(crate) fn settle(
        &mut self,
        id: &str,
        result: Result<Value, CallFailure>,
    ) -> Option<String> {
        let Flight { surface, key } = self.in_flight.remove(id)?;
        if let Some(key) = key {
            let slot = (surface.clone(), key);
            self.shared.remove(&slot);
            self.evict_for(&slot);
            self.settled += 1;
            self.cache.insert(slot, (self.settled, result));
        }
        Some(surface)
    }

    /// Drops everything held for `surface`, giving the ids of the calls it ends.
    pub(crate) fn forget_surface(&mut self, surface: &str) -> Vec<String> {
        self.shared.retain(|(owner, _), _| owner != surface);
        self.cache.retain(|(owner, _), _| owner != surface);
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

    /// Drops the settled answer of `key` on `surface`, so the next binding asks again.
    pub(crate) fn forget(&mut self, surface: &str, key: &CallKey) {
        self.cache.remove(&(surface.to_owned(), key.clone()));
    }

    /// How many calls wait for an answer.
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
}

impl SurfaceRouter<'_> {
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
        self.calls.in_flight.insert(
            id,
            Flight {
                surface: self.surface.to_owned(),
                key,
            },
        );
        Routed::Pending
    }
}

impl Router for SurfaceRouter<'_> {
    fn agent_call(&mut self, request: AgentRequest, mode: Mode) -> Routed {
        if !self.calls.routing {
            let failure = CallFailure::new(CallFailure::NO_LISTENER, "No agent to send to");
            return Routed::Failed {
                error: failure.error(),
                reported: false,
            };
        }
        if mode == Mode::Imperative {
            return self.send(request, None);
        }
        let slot = (self.surface.to_owned(), CallKey::of(&request));
        if let Some(settled) = self.calls.cache.get(&slot) {
            return match &settled.1 {
                Ok(value) => Routed::Value(value.clone()),
                Err(failure) => Routed::Failed {
                    error: failure.error(),
                    reported: true,
                },
            };
        }
        if self.calls.shared.contains_key(&slot) {
            return Routed::Pending;
        }
        self.send(request, Some(slot.1))
    }
}

#[cfg(test)]
#[path = "pending_tests.rs"]
mod tests;
