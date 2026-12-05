//! What the action and RPC handlers share: a catalog derived from the basic one, its functions
//! bound, and a processor holding a surface.

use std::sync::Arc;

use a2ui_catalog_basic::{BasicOptions, CATALOG_ID};
use a2ui_runtime::{
    Catalog, CatalogSet, Clock, Derivation, DeriveEntry, FunctionRegistry, MessageProcessor,
};
use serde_json::{Value, json};

/// A function the case's catalog declares: its name and its schema document.
pub type Declared = (String, Value);

/// The declaration of function `name`: a call to it with `args` of the given schema.
///
/// `callers` is `allowedCallers` and `activation` is `requiresUserActivation`; each is left out
/// of the document when it is `None`, which makes the function renderer-only.
pub fn declare(
    name: &str,
    return_type: &str,
    args: Value,
    callers: Option<&str>,
    activation: Option<bool>,
) -> Declared {
    let mut schema = json!({
        "type": "object",
        "returnType": return_type,
        "properties": {"@call": {"const": name}, "args": args},
        "required": ["@call", "args"],
    });
    if let Some(callers) = callers {
        schema["allowedCallers"] = json!(callers);
    }
    if let Some(activation) = activation {
        schema["requiresUserActivation"] = json!(activation);
    }
    (name.to_owned(), schema)
}

/// The basic catalog under `id`, with every basic function kept and `declared` defined besides.
pub fn catalog(id: &str, declared: &[Declared], at: &str) -> Result<Catalog, String> {
    let basic =
        a2ui_catalog_basic::catalog().map_err(|err| format!("{at}: basic catalog: {err}"))?;
    let mut entries: Vec<DeriveEntry> = basic
        .functions()
        .filter(|function| declared.iter().all(|(name, _)| name != function.name()))
        .map(|function| DeriveEntry::Keep(function.name().to_owned()))
        .collect();
    entries.extend(
        declared
            .iter()
            .map(|(name, schema)| DeriveEntry::Define(name.clone(), schema.clone())),
    );
    basic
        .derive(&Derivation::new(id).functions(entries))
        .map_err(|err| format!("{at}: catalog '{id}': {err}"))
}

/// A registry binding the basic catalog's functions, with the default options.
pub fn basic_registry(at: &str) -> Result<FunctionRegistry, String> {
    let mut registry = FunctionRegistry::new();
    a2ui_catalog_basic::functions(&mut registry, BasicOptions::default())
        .map_err(|err| format!("{at}: basic functions not registered: {err}"))?;
    Ok(registry)
}

/// Binds in `registry` the basic functions `catalog` kept, as the basic catalog binds them.
pub fn bind_basic(
    registry: &mut FunctionRegistry,
    catalog: &Catalog,
    at: &str,
) -> Result<(), String> {
    for function in catalog.functions() {
        let Some(implementation) = registry.implementation(CATALOG_ID, function.name()) else {
            continue;
        };
        let implementation = Arc::clone(implementation);
        registry
            .register(catalog, function.name(), move |args, context| {
                implementation(args, context)
            })
            .map_err(|err| format!("{at}: '{}' not bound: {err}", function.name()))?;
    }
    Ok(())
}

/// A processor over `catalogs` with `registry` and `clock`, holding no surface.
pub fn processor(
    catalogs: Vec<Catalog>,
    registry: FunctionRegistry,
    clock: Arc<dyn Clock>,
    at: &str,
) -> Result<MessageProcessor, String> {
    let mut set = CatalogSet::new();
    for catalog in catalogs {
        set.insert(catalog)
            .map_err(|err| format!("{at}: catalog not registered: {err}"))?;
    }
    Ok(MessageProcessor::new(set, clock).with_functions(registry))
}

/// A processor over `catalogs` with `registry` and `clock`, holding `surface`.
///
/// The surface uses catalog `catalog_id` and starts with `model`.
pub fn processor_with_surface(
    catalogs: Vec<Catalog>,
    registry: FunctionRegistry,
    clock: Arc<dyn Clock>,
    surface: (&str, &str, &Value),
    at: &str,
) -> Result<MessageProcessor, String> {
    let mut processor = processor(catalogs, registry, clock, at)?;
    create_surface(&mut processor, surface, at)?;
    Ok(processor)
}

/// Creates surface `(id, catalog_id, model)` on `processor`.
pub fn create_surface(
    processor: &mut MessageProcessor,
    surface: (&str, &str, &Value),
    at: &str,
) -> Result<(), String> {
    let (id, catalog_id, model) = surface;
    let create = json!({"surfaceId": id, "catalogId": catalog_id, "dataModel": model});
    processor
        .handle_batch(&json!([{"version": "1.0", "createSurface": create}]))
        .map(|_| ())
        .map_err(|err| format!("{at}: surface '{id}' not created: {err}"))
}
