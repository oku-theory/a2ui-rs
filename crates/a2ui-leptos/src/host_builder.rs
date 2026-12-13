//! The builder of a [`Host`]: its catalogs, renderers, callbacks, clock, locale, URL opener, media
//! URL policy and call timeout.

use std::fmt;
use std::sync::Arc;

use a2ui_catalog_basic::{BasicOptions, Locale, UrlOpener};
use a2ui_runtime::{
    Catalog, CatalogSet, Clock, FunctionRegistry, MessageProcessor, RendererMessage, Settled,
    ValidationRules,
};
use snafu::{OptionExt, ResultExt};

use crate::error::{Error, MissingOutboundSnafu, SetupSnafu};
use crate::host::{Callbacks, ErrorFn, Host, OutboundFn, SettledFn};
use crate::registry::RendererRegistry;
use crate::timer::Timer;
use crate::url_policy::UrlPolicy;

/// Binds functions of the host's own in a registry that already holds the basic catalog's.
type BindFn = Box<dyn FnOnce(&mut FunctionRegistry) -> Result<(), a2ui_runtime::Error>>;

/// A builder of a [`Host`], from [`Host::builder`].
///
/// A host starts with no renderer: every resolved node shows the hidden `render-error`
/// fallback until [`HostBuilder::registry`] gives it renderers.
///
/// In a browser the clock, the timer and the URL opener default to the page's. Built natively, a
/// host needs [`HostBuilder::clock`], has no timer (call [`Host::expire`] yourself) and opens no
/// URL.
#[must_use = "a builder does nothing until `build`"]
pub struct HostBuilder {
    catalogs: Vec<Catalog>,
    registry: RendererRegistry,
    url_policy: UrlPolicy,
    rules: ValidationRules,
    outbound: Option<OutboundFn>,
    error: Option<ErrorFn>,
    settled: Option<SettledFn>,
    clock: Option<Arc<dyn Clock>>,
    options: BasicOptions,
    timeout_ms: Option<u64>,
    timer: Option<Box<dyn Timer>>,
    bindings: Vec<BindFn>,
}

impl fmt::Debug for HostBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostBuilder")
            .field("catalogs", &self.catalogs.len())
            .field("registry", &self.registry)
            .field("url_policy", &self.url_policy)
            .field("rules", &self.rules)
            .field("on_outbound", &self.outbound.is_some())
            .field("on_error", &self.error.is_some())
            .field("on_settled", &self.settled.is_some())
            .field("clock", &self.clock)
            .field("options", &self.options)
            .field("timeout_ms", &self.timeout_ms)
            .field("functions", &self.bindings.len())
            .finish_non_exhaustive()
    }
}

impl HostBuilder {
    pub(crate) fn new(catalog: Catalog) -> Self {
        Self {
            catalogs: vec![catalog],
            registry: RendererRegistry::new(),
            url_policy: UrlPolicy::default(),
            rules: ValidationRules::strict(),
            outbound: None,
            error: None,
            settled: None,
            clock: None,
            options: default_options(),
            timeout_ms: None,
            timer: None,
            bindings: Vec::new(),
        }
    }

    /// Also loads `catalog`, so a surface's components may name it by `catalogId`.
    pub fn catalog(mut self, catalog: Catalog) -> Self {
        self.catalogs.push(catalog);
        self
    }

    /// Renders nodes with the renderers of `registry`, in place of the empty default.
    pub fn registry(mut self, registry: RendererRegistry) -> Self {
        self.registry = registry;
        self
    }

    /// Checks the agent's components under `rules`, in place of [`ValidationRules::strict`].
    ///
    /// A child named before it arrives renders as pending only under rules allowing dangling
    /// references, and a component of an unknown type as its fallback only under rules allowing
    /// unknown elements: strict rules refuse the message.
    pub fn rules(mut self, rules: ValidationRules) -> Self {
        self.rules = rules;
        self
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

    /// Loads media (Image, Video and AudioPlayer sources, a Video poster) only from the URLs
    /// `policy` admits; by default, any `http`, `https` or relative URL.
    pub fn url_policy(mut self, policy: UrlPolicy) -> Self {
        self.url_policy = policy;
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

    /// Binds local functions of the host's own once the basic catalog's are bound.
    ///
    /// `bind` registers each with [`FunctionRegistry::register`] against the catalog that
    /// declares it; a binding replaces a basic one of the same catalog and name. Bindings run in
    /// the order they were given.
    pub fn functions(
        mut self,
        bind: impl FnOnce(&mut FunctionRegistry) -> Result<(), a2ui_runtime::Error> + 'static,
    ) -> Self {
        self.bindings.push(Box::new(bind));
        self
    }

    /// Builds the host.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::MissingOutbound`](crate::ErrorKind::MissingOutbound) with no
    /// [`HostBuilder::on_outbound`], [`ErrorKind::MissingClock`](crate::ErrorKind::MissingClock)
    /// natively with no [`HostBuilder::clock`], and [`ErrorKind::Setup`](crate::ErrorKind::Setup)
    /// when the catalog, the basic functions or a [`HostBuilder::functions`] binding cannot be
    /// set up.
    pub fn build(self) -> Result<Host, Error> {
        let outbound = self.outbound.context(MissingOutboundSnafu)?;
        let clock = match self.clock {
            Some(clock) => clock,
            None => default_clock()?,
        };
        let mut catalogs = CatalogSet::new();
        for catalog in self.catalogs {
            catalogs.insert(catalog).context(SetupSnafu)?;
        }
        let mut functions = FunctionRegistry::new();
        a2ui_catalog_basic::functions(&mut functions, self.options).context(SetupSnafu)?;
        for bind in self.bindings {
            bind(&mut functions).context(SetupSnafu)?;
        }
        let mut processor = MessageProcessor::new(catalogs, Arc::clone(&clock))
            .with_nodes(true)
            .with_rules(self.rules)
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
        Ok(Host::from_parts(
            processor,
            callbacks,
            clock,
            timer,
            self.registry,
            self.url_policy,
        ))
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
