//! The host: one processor, the node table of its surfaces, one timer, and the calls into them.
//!
//! Every call queues an op; the outermost call runs the queue (decision 139), so a callback, an
//! effect or a DOM event calling back into the host never re-enters the processor. Each op's
//! outcome is routed in full (decision 140): its node changes apply in one batch, then its
//! messages go to `on_outbound`, then its errors, then its settled calls.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use a2ui_runtime::{
    AgentMessage, Clock, MessageProcessor, NodeId, Outcome, RendererMessage, Settled,
};
use leptos::prelude::{
    GetUntracked, Owner, RwSignal, Set, StoredValue, UpdateValue, WithValue, untrack,
};
use leptos::reactive::effect::batch;
use serde_json::Value;
use snafu::{IntoError, OptionExt};

use crate::error::{DisposedSnafu, Error, RuntimeSnafu};
use crate::queue::Queue;
use crate::registry::{RenderFn, RendererRegistry};
use crate::schedule::{delay_ms, may_expire};
use crate::table::NodeTable;
use crate::timer::Timer;
use crate::url_policy::UrlPolicy;
use crate::view::{NodeView, copy_changes};

pub use crate::host_builder::HostBuilder;

/// What the host hands the agent: each message, in order.
pub(crate) type OutboundFn = Box<dyn Fn(RendererMessage)>;
/// Where the host reports an error: the runtime's, or its own from a timer or a teardown.
pub(crate) type ErrorFn = Box<dyn Fn(&Error)>;
/// Where the host reports a call to the agent that ended.
pub(crate) type SettledFn = Box<dyn Fn(&Settled)>;

/// The host's callbacks; only `outbound` is required.
pub(crate) struct Callbacks {
    pub(crate) outbound: OutboundFn,
    pub(crate) error: Option<ErrorFn>,
    pub(crate) settled: Option<SettledFn>,
}

/// One call into the processor.
#[derive(Debug)]
enum Op {
    Handle(Box<AgentMessage>),
    Write {
        surface: String,
        node: NodeId,
        property: String,
        value: Value,
    },
    Invoke {
        surface: String,
        node: NodeId,
        property: String,
        options: Option<Value>,
        user_activation: bool,
    },
    Expire,
    Unmount(String),
}

/// The renderer's host: the processor of every surface it shows, and the calls into it.
///
/// Built with [`Host::builder`]. Dropping it disposes the processor (every call in flight ends
/// `CANCELLED`, reported to `on_settled`) and cancels its timer.
///
/// Each method returns once the queue is empty. Called while another call runs (from
/// `on_outbound`, an effect, a DOM event), it only queues its op and returns `Ok`; the running
/// call runs it next and returns its error.
pub struct Host {
    inner: Rc<Inner>,
}

pub(crate) struct Inner {
    this: Weak<Inner>,
    owner: Owner,
    processor: StoredValue<MessageProcessor>,
    table: RefCell<NodeTable>,
    queue: Queue<Op>,
    callbacks: Callbacks,
    clock: Arc<dyn Clock>,
    timer: Box<dyn Timer>,
    last_expire: Cell<Option<u64>>,
    mounted: RefCell<BTreeSet<String>>,
    /// The root node of each mounted surface, which its view follows.
    roots: RefCell<HashMap<String, RwSignal<Option<NodeId>>>>,
    registry: RendererRegistry,
    url_policy: UrlPolicy,
    #[cfg(target_arch = "wasm32")]
    visibility: RefCell<Option<leptos::prelude::WindowListenerHandle>>,
}

impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host")
            .field("nodes", &self.inner.table.borrow().len())
            .field("mounted", &self.inner.mounted.borrow().len())
            .finish_non_exhaustive()
    }
}

impl Host {
    /// A builder of a host for surfaces on `catalog`.
    pub fn builder(catalog: a2ui_runtime::Catalog) -> HostBuilder {
        HostBuilder::new(catalog)
    }

    pub(crate) fn from_parts(
        processor: MessageProcessor,
        callbacks: Callbacks,
        clock: Arc<dyn Clock>,
        timer: Box<dyn Timer>,
        registry: RendererRegistry,
        url_policy: UrlPolicy,
    ) -> Self {
        let owner = Owner::new();
        let (processor, table) =
            owner.with(|| (StoredValue::new(processor), NodeTable::new(owner.clone())));
        let inner = Rc::new_cyclic(|this| Inner {
            this: this.clone(),
            owner,
            processor,
            table: RefCell::new(table),
            queue: Queue::default(),
            callbacks,
            clock,
            timer,
            last_expire: Cell::new(None),
            mounted: RefCell::new(BTreeSet::new()),
            roots: RefCell::new(HashMap::new()),
            registry,
            url_policy,
            #[cfg(target_arch = "wasm32")]
            visibility: RefCell::new(None),
        });
        #[cfg(target_arch = "wasm32")]
        inner.listen_visibility();
        Self { inner }
    }

    /// Applies `message` from the agent, after expiring the calls whose deadline came.
    ///
    /// A message the runtime refuses is reported to the agent and to `on_error`; it is not an
    /// `Err` here.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Disposed`](crate::ErrorKind::Disposed) when the processor is gone, or a
    /// node-table error when the changes cannot apply.
    pub fn handle(&self, message: AgentMessage) -> Result<(), Error> {
        self.inner.run([Op::Expire, Op::Handle(Box::new(message))])
    }

    /// Writes `value` through the bound property `property` of node `node` of `surface`.
    ///
    /// # Errors
    ///
    /// As [`Host::handle`].
    pub fn write(
        &self,
        surface: &str,
        node: NodeId,
        property: &str,
        value: Value,
    ) -> Result<(), Error> {
        self.inner.run([Op::Write {
            surface: surface.to_owned(),
            node,
            property: property.to_owned(),
            value,
        }])
    }

    /// Fires the action of property `property` of node `node` of `surface`.
    ///
    /// `user_activation` is `true` for a user gesture (a click), `false` for a programmatic call;
    /// `options` is the renderer's metadata envelope, `{"extensions": {...}}`.
    ///
    /// # Errors
    ///
    /// As [`Host::handle`].
    pub fn invoke_with(
        &self,
        surface: &str,
        node: NodeId,
        property: &str,
        options: Option<Value>,
        user_activation: bool,
    ) -> Result<(), Error> {
        self.inner.run([Op::Invoke {
            surface: surface.to_owned(),
            node,
            property: property.to_owned(),
            options,
            user_activation,
        }])
    }

    /// Ends the calls whose deadline came, unless the last pass that found one due is under
    /// [`MIN_EXPIRE_INTERVAL_MS`](crate::MIN_EXPIRE_INTERVAL_MS) old.
    ///
    /// A pass that finds no call due starts no back-off, so it delays no later timeout.
    ///
    /// The host's timer and a page becoming visible call it too.
    ///
    /// # Errors
    ///
    /// As [`Host::handle`].
    pub fn expire(&self) -> Result<(), Error> {
        self.inner.run([Op::Expire])
    }

    /// How many watchers are alive: the runtime's watched paths plus the table's nodes.
    ///
    /// A diagnostic: it falls to zero once every surface is unmounted or deleted.
    pub fn live_watchers(&self) -> usize {
        let watched = self
            .inner
            .processor
            .try_with_value(MessageProcessor::watcher_count)
            .unwrap_or(0);
        watched + self.inner.table.borrow().len()
    }

    /// The data model of surface `surface`, whole; `None` when there is no such surface.
    pub fn data_model(&self, surface: &str) -> Option<serde_json::Value> {
        self.inner
            .processor
            .try_with_value(|processor| {
                let model = processor.surface(surface)?.data_model();
                model.get(&a2ui_runtime::Pointer::root()).cloned()
            })
            .flatten()
    }

    /// The nodes of surface `surface` that stand for component `component`, in ascending id
    /// order: one per item of a template, none for a component no node stands for.
    pub fn nodes(&self, surface: &str, component: &str) -> Vec<NodeId> {
        self.inner
            .processor
            .try_with_value(|processor| processor.nodes_of(surface, component))
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn inner(&self) -> &Inner {
        &self.inner
    }
}

impl Inner {
    /// Queues `ops` and, as the outermost call, runs the queue, then sets the timer.
    fn run(&self, ops: impl IntoIterator<Item = Op>) -> Result<(), Error> {
        self.queue
            .run(ops, |op| self.step(op), |error| self.report_host(error))
    }

    /// Runs `op` and routes its outcome.
    fn step(&self, op: Op) -> Result<(), Error> {
        let now = self.clock.now_ms();
        if matches!(op, Op::Expire) && !may_expire(now, self.last_expire.get()) {
            return self.reschedule();
        }
        let expiring = matches!(op, Op::Expire);
        let (due, result, views, roots) = self
            .processor
            .try_update_value(|processor| {
                let due = processor
                    .next_deadline_ms()
                    .is_some_and(|deadline| deadline <= now);
                let result = call(processor, op);
                let views = result
                    .as_ref()
                    .ok()
                    .map(|outcome| copy_changes(processor, &outcome.changes.nodes));
                let roots: Vec<(String, Option<NodeId>)> = self
                    .mounted
                    .borrow()
                    .iter()
                    .map(|surface| (surface.clone(), processor.root(surface)))
                    .collect();
                (due, result, views, roots)
            })
            .context(DisposedSnafu)?;
        if expiring && due {
            self.expired_at(now);
        }
        let applied = batch(|| {
            let applied = views.map_or(Ok(()), |views| {
                views.and_then(|views| NodeTable::apply(&self.table, views))
            });
            self.set_roots(roots);
            applied
        });
        match result {
            Ok(outcome) => self.route(outcome),
            Err(error) => self.report(error),
        }
        let rescheduled = self.reschedule();
        applied.and(rescheduled)
    }

    /// Hands `outcome`'s messages, errors and settled calls to the callbacks, in that order.
    fn route(&self, outcome: Outcome) {
        for message in outcome.outbound {
            (self.callbacks.outbound)(message);
        }
        for error in outcome.errors {
            self.report(error);
        }
        if let Some(settled) = &self.callbacks.settled {
            outcome.settled.iter().for_each(settled);
        }
    }

    /// Points each mounted surface's view at its root, when it changed.
    fn set_roots(&self, roots: Vec<(String, Option<NodeId>)>) {
        let changed: Vec<(RwSignal<Option<NodeId>>, Option<NodeId>)> = {
            let signals = self.roots.borrow();
            roots
                .into_iter()
                .filter_map(|(surface, root)| {
                    let signal = *signals.get(&surface)?;
                    (signal.try_get_untracked()? != root).then_some((signal, root))
                })
                .collect()
        };
        for (signal, root) in changed {
            signal.set(root);
        }
    }

    /// The signal of node `node`, if the table holds it.
    pub(crate) fn signal(&self, node: NodeId) -> Option<RwSignal<NodeView>> {
        self.table.borrow().signal(node)
    }

    /// The renderer of component type `kind`.
    pub(crate) fn renderer(&self, kind: &str) -> Option<Rc<RenderFn>> {
        self.registry.renderer(kind)
    }

    /// The policy every media URL passes.
    pub(crate) fn url_policy(&self) -> &UrlPolicy {
        &self.url_policy
    }

    /// Sends `error` to the agent and reports it to `on_error`.
    fn report(&self, error: a2ui_runtime::Error) {
        (self.callbacks.outbound)(RendererMessage::error(&error));
        self.report_host(Error::from(RuntimeSnafu.into_error(error)));
    }

    /// Writes `value` through `property` of `node` of `surface`, as a control's input.
    ///
    /// No caller receives the error, so it is reported.
    pub(crate) fn write(&self, surface: &str, node: NodeId, property: &str, value: Value) {
        let write = Op::Write {
            surface: surface.to_owned(),
            node,
            property: property.to_owned(),
            value,
        };
        if let Err(error) = self.run([write]) {
            self.report_host(error);
        }
    }

    /// Fires the action of `property` of `node` of `surface`, as a control's activation.
    ///
    /// No caller receives the error, so it is reported.
    pub(crate) fn invoke(
        &self,
        surface: &str,
        node: NodeId,
        property: &str,
        user_activation: bool,
    ) {
        let invoke = Op::Invoke {
            surface: surface.to_owned(),
            node,
            property: property.to_owned(),
            options: None,
            user_activation,
        };
        if let Err(error) = self.run([invoke]) {
            self.report_host(error);
        }
    }

    /// Reports a host error no caller receives: from the timer, a page event, a teardown or a
    /// renderer.
    pub(crate) fn report_host(&self, error: Error) {
        // Untracked: called from a render effect, the callback's reads must not subscribe it.
        if let Some(report) = &self.callbacks.error {
            untrack(|| report(&error));
        }
    }

    /// Sets the timer for the next expire pass, or clears it when no call has a deadline.
    fn reschedule(&self) -> Result<(), Error> {
        let deadline = self
            .processor
            .try_with_value(MessageProcessor::next_deadline_ms)
            .flatten();
        let Some(delay) = delay_ms(self.clock.now_ms(), deadline, self.last_expire.get()) else {
            self.timer.clear();
            return Ok(());
        };
        let this = self.this.clone();
        self.timer.set(
            delay,
            Box::new(move || {
                if let Some(inner) = this.upgrade()
                    && let Err(error) = inner.run([Op::Expire])
                {
                    inner.report_host(error);
                }
            }),
        )
    }

    /// Runs `expire` each time the page becomes visible: a background tab throttles timers.
    #[cfg(target_arch = "wasm32")]
    fn listen_visibility(&self) {
        let this = self.this.clone();
        let handle =
            leptos::prelude::window_event_listener_untyped("visibilitychange", move |_| {
                if let Some(inner) = this.upgrade()
                    && let Err(error) = inner.run([Op::Expire])
                {
                    inner.report_host(error);
                }
            });
        *self.visibility.borrow_mut() = Some(handle);
    }

    /// Notes the time of an expire pass that found a call due: it starts the back-off.
    fn expired_at(&self, now: u64) {
        self.last_expire.set(Some(now));
    }
}

/// Runs `op` on `processor`.
fn call(processor: &mut MessageProcessor, op: Op) -> Result<Outcome, a2ui_runtime::Error> {
    match op {
        Op::Handle(message) => processor.handle(&message),
        Op::Write {
            surface,
            node,
            property,
            value,
        } => processor.write(&surface, node, &property, value),
        Op::Invoke {
            surface,
            node,
            property,
            options,
            user_activation,
        } => processor.invoke_with(&surface, node, &property, options, user_activation),
        Op::Expire => Ok(processor.expire()),
        Op::Unmount(surface) => {
            let mut outcome = processor.dispose_surface(&surface);
            outcome.merge(processor.cancel_surface_calls(&surface));
            Ok(outcome)
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.timer.clear();
        #[cfg(target_arch = "wasm32")]
        if let Some(listener) = self.visibility.take() {
            listener.remove();
        }
        if let Some(outcome) = self.processor.try_update_value(MessageProcessor::dispose) {
            self.route(outcome);
        }
        self.owner.cleanup();
    }
}

#[path = "mount.rs"]
mod mount;

pub use mount::UnmountHandle;

#[cfg(feature = "ssr")]
#[path = "render.rs"]
mod render;

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;

#[cfg(all(test, target_arch = "wasm32"))]
#[path = "host_browser_tests.rs"]
mod browser_tests;
