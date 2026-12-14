//! A case's host, as the browser runner and the server-render goldens both build it.

use a2ui_conformance::handlers::{bind_test_functions, test_catalog};
use a2ui_leptos::{Error, Host, NodeCtx, RendererRegistry};
use a2ui_runtime::{Catalog, Prop, ValidationRules};
use leptos::prelude::{ClassAttribute, ElementChild, IntoAny};
use serde_json::{Map, Value};

#[cfg(target_arch = "wasm32")]
use super::runner::AccessibilityCase;
use super::runner::{AdapterCase, Op};

/// The one catalog file the suites name, relative to `conformance/`.
const BASIC: &str = "catalogs/basic/v1/catalog.json";

/// The catalog the suite names `path`; only the basic catalog is known.
fn catalog(path: &str, at: &str) -> Result<Catalog, String> {
    if path != BASIC {
        return Err(format!("{at}: unknown catalog file `{path}`"));
    }
    a2ui_catalog_basic::fresh_catalog().map_err(|error| format!("{at}: basic catalog: {error}"))
}

/// The basic renderers, and a `StatusBadge` for the custom catalog a case defines inline.
fn registry() -> RendererRegistry {
    RendererRegistry::basic().with("StatusBadge", |ctx: &NodeCtx| {
        let ctx = *ctx;
        Ok(leptos::html::span()
            .class("status-badge")
            .child(move || match ctx.prop("badgeText") {
                Some(
                    Prop::Plain(Value::String(text))
                    | Prop::Binding {
                        value: Value::String(text),
                        ..
                    },
                ) => text,
                _ => String::new(),
            })
            .into_any())
    })
}

/// What a case's host is built from: its catalogs, rules and messages.
pub struct HostSpec<'a> {
    catalog_paths: Vec<&'a str>,
    catalogs: &'a [Map<String, Value>],
    strict: bool,
    messages: Vec<Value>,
}

impl<'a> HostSpec<'a> {
    /// The host adapter case `case` names.
    pub fn adapter(case: &'a AdapterCase) -> Self {
        Self {
            catalog_paths: case.catalog_paths.iter().map(String::as_str).collect(),
            catalogs: &case.catalogs,
            strict: case.strict,
            messages: case
                .steps
                .iter()
                .flat_map(|step| match &step.op {
                    Op::ProcessMessages { messages } => messages.clone(),
                    _ => Vec::new(),
                })
                .collect(),
        }
    }

    /// The host accessibility case `case` names: strict, on its one catalog.
    #[cfg(target_arch = "wasm32")]
    pub fn accessibility(case: &'a AccessibilityCase) -> Self {
        Self {
            catalog_paths: vec![case.catalog_path.as_str()],
            catalogs: &[],
            strict: true,
            messages: case
                .steps
                .iter()
                .flat_map(|step| step.messages.clone())
                .collect(),
        }
    }
}

/// The host `spec` describes and the surface it renders, its test functions bound, what it
/// sends handed to `on_outbound` and what it reports to `on_error`.
pub fn case_host(
    spec: &HostSpec<'_>,
    at: &str,
    on_outbound: impl Fn(Value) + 'static,
    on_error: impl Fn(&Error) + 'static,
) -> Result<(Host, String), String> {
    let mut catalogs = spec
        .catalog_paths
        .iter()
        .map(|path| catalog(path, at))
        .collect::<Result<Vec<_>, _>>()?;
    for inline in spec.catalogs {
        let document = Value::Object(inline.clone());
        catalogs.push(
            Catalog::from_json(&document, None, None)
                .map_err(|error| format!("{at}: inline catalog: {error}"))?,
        );
    }
    let rules = if spec.strict {
        ValidationRules::strict()
    } else {
        ValidationRules::permissive()
    };
    let messages = &spec.messages;
    // The basic catalog also declares the suite's test functions, which the host binds.
    let basic = a2ui_catalog_basic::CATALOG_ID;
    let catalogs = catalogs
        .into_iter()
        .map(|catalog| {
            if catalog.id() == basic {
                test_catalog(at)
            } else {
                Ok(catalog)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    // `Catalog` is not `Clone`: the binding gets a twin of the one the host holds.
    let bound = catalogs
        .iter()
        .any(|catalog| catalog.id() == basic)
        .then(|| test_catalog(at))
        .transpose()?;
    let model = data_model(messages);
    let mut catalogs = catalogs.into_iter();
    let first = catalogs
        .next()
        .ok_or_else(|| format!("{at}: the case names no catalog"))?;
    let builder = catalogs.fold(Host::builder(first), |builder, catalog| {
        builder.catalog(catalog)
    });
    // Natively there is no browser clock: a fixed one keeps the goldens' render deterministic.
    #[cfg(not(target_arch = "wasm32"))]
    let builder = builder.clock(std::sync::Arc::new(a2ui_runtime::FixedClock::new(0)));
    let host = builder
        .registry(registry())
        .rules(rules)
        .functions(move |registry| match bound {
            Some(catalog) => bind_test_functions(registry, &catalog, &model),
            None => Ok(()),
        })
        // A case's `openUrl` must not navigate the test page away.
        .url_opener(std::sync::Arc::new(a2ui_catalog_basic::NoOpener))
        .on_outbound(move |message| on_outbound(message.to_json()))
        .on_error(move |error: &Error| on_error(error))
        .build()
        .map_err(|error| format!("{at}: host: {error}"))?;
    let surface =
        surface_id(messages).ok_or_else(|| format!("{at}: no createSurface names the surface"))?;
    Ok((host, surface))
}

/// The surface id of the first `createSurface` among `messages`.
fn surface_id(messages: &[Value]) -> Option<String> {
    messages.iter().find_map(|message| {
        message
            .get("createSurface")?
            .get("surfaceId")?
            .as_str()
            .map(str::to_owned)
    })
}

/// The data model the first `createSurface` among `messages` starts with, `{}` when none.
fn data_model(messages: &[Value]) -> Value {
    messages
        .iter()
        .find_map(|message| message.get("createSurface")?.get("dataModel").cloned())
        .unwrap_or_else(|| Value::Object(Map::new()))
}
