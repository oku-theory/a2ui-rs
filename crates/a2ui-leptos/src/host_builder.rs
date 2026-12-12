//! The builder of a [`Host`]: its catalog, callbacks, clock, locale, URL opener and call timeout.

use std::fmt;
use std::sync::Arc;

use a2ui_catalog_basic::{BasicOptions, Locale, UrlOpener};
use a2ui_runtime::{
    Catalog, CatalogSet, Clock, FunctionRegistry, MessageProcessor, RendererMessage, Settled,
};
use snafu::{OptionExt, ResultExt};

use crate::error::{Error, MissingOutboundSnafu, SetupSnafu};
use crate::host::{Callbacks, ErrorFn, Host, OutboundFn, SettledFn};
use crate::timer::Timer;

/// A builder of a [`Host`], from [`Host::builder`].
///
/// In a browser the clock, the timer and the URL opener default to the page's. Built natively, a
/// host needs [`HostBuilder::clock`], has no timer (call [`Host::expire`] yourself) and opens no
/// URL.
#[must_use = "a builder does nothing until `build`"]
pub struct HostBuilder {
    catalog: Catalog,
    outbound: Option<OutboundFn>,
    error: Option<ErrorFn>,
    settled: Option<SettledFn>,
    clock: Option<Arc<dyn Clock>>,
    options: BasicOptions,
    timeout_ms: Option<u64>,
    timer: Option<Box<dyn Timer>>,
}

impl fmt::Debug for HostBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostBuilder")
            .field("on_outbound", &self.outbound.is_some())
            .field("on_error", &self.error.is_some())
            .field("on_settled", &self.settled.is_some())
            .field("clock", &self.clock)
            .field("options", &self.options)
            .field("timeout_ms", &self.timeout_ms)
            .finish_non_exhaustive()
    }
}

impl HostBuilder {
    pub(crate) fn new(catalog: Catalog) -> Self {
        Self {
            catalog,
            outbound: None,
            error: None,
            settled: None,
            clock: None,
            options: default_options(),
            timeout_ms: None,
            timer: None,
        }
    }

    /// Hands each message for the agent to `send`, in order; required.
    pub fn on_outbound(mut self, send: impl Fn(RendererMessage) + 'static) -> Self {
        self.outbound = Some(Box::new(send));
        self
    }

    /// Reports each error to `report`: the runtime's (also sent to the agent) and the host's own
    /// from a timer, a page event or an unmount.
    pub fn on_error(mut self, report: impl Fn(&Error) + 'static) -> Self {
        self.error = Some(Box::new(report));
        self
    }

    /// Reports each call to the agent that ended (answered, failed, timed out or cancelled).
    pub fn on_settled(mut self, report: impl Fn(&Settled) + 'static) -> Self {
        self.settled = Some(Box::new(report));
        self
    }

    /// Reads the time from `clock` instead of the browser's.
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Formats numbers, currencies and dates in `locale`; the default is `en-US`.
    pub fn locale(mut self, locale: Arc<dyn Locale>) -> Self {
        self.options.locale = locale;
        self
    }

    /// Hands each URL `openUrl` allows to `opener` instead of a new browser tab.
    pub fn url_opener(mut self, opener: Arc<dyn UrlOpener>) -> Self {
        self.options.url_opener = opener;
        self
    }

    /// Ends a call to the agent `timeout_ms` after it starts, unless the call names its own.
    pub fn call_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = Some(timeout_ms);
        self
    }

    #[cfg(test)]
    pub(crate) fn timer(mut self, timer: Box<dyn Timer>) -> Self {
        self.timer = Some(timer);
        self
    }

    /// Builds the host.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::MissingOutbound`](crate::ErrorKind::MissingOutbound) with no
    /// [`HostBuilder::on_outbound`], [`ErrorKind::MissingClock`](crate::ErrorKind::MissingClock)
    /// natively with no [`HostBuilder::clock`], and [`ErrorKind::Setup`](crate::ErrorKind::Setup)
    /// when the catalog or the basic functions cannot be set up.
    pub fn build(self) -> Result<Host, Error> {
        let outbound = self.outbound.context(MissingOutboundSnafu)?;
        let clock = match self.clock {
            Some(clock) => clock,
            None => default_clock()?,
        };
        let mut catalogs = CatalogSet::new();
        catalogs.insert(self.catalog).context(SetupSnafu)?;
        let mut functions = FunctionRegistry::new();
        a2ui_catalog_basic::functions(&mut functions, self.options).context(SetupSnafu)?;
        let mut processor = MessageProcessor::new(catalogs, Arc::clone(&clock))
            .with_nodes(true)
            .with_functions(functions);
        if let Some(timeout_ms) = self.timeout_ms {
            processor = processor.with_default_timeout_ms(timeout_ms);
        }
        let timer = self.timer.unwrap_or_else(default_timer);
        let callbacks = Callbacks {
            outbound,
            error: self.error,
            settled: self.settled,
        };
        Ok(Host::from_parts(processor, callbacks, clock, timer))
    }
}

#[cfg(target_arch = "wasm32")]
fn default_options() -> BasicOptions {
    BasicOptions {
        url_opener: Arc::new(crate::browser::BrowserUrlOpener),
        ..BasicOptions::default()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn default_options() -> BasicOptions {
    BasicOptions::default()
}

#[cfg(target_arch = "wasm32")]
#[expect(clippy::unnecessary_wraps, reason = "the native default is an error")]
fn default_clock() -> Result<Arc<dyn Clock>, Error> {
    Ok(Arc::new(crate::browser::BrowserClock))
}

#[cfg(not(target_arch = "wasm32"))]
fn default_clock() -> Result<Arc<dyn Clock>, Error> {
    Err(crate::error::MissingClockSnafu.build().into())
}

#[cfg(target_arch = "wasm32")]
fn default_timer() -> Box<dyn Timer> {
    Box::new(crate::timer::BrowserTimer::default())
}

#[cfg(not(target_arch = "wasm32"))]
fn default_timer() -> Box<dyn Timer> {
    Box::new(crate::timer::NoTimer)
}
