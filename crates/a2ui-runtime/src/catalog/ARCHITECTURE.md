# catalog

v1.0 catalogs: the components and functions an agent may use on a surface.

- `load`: `Catalog::from_json` checks a catalog (depth, nodes, id, version, string
  `instructions`, `$ref` rules, UAX #31 names, callers, metadata, entry caps). `entries` keeps the
  entries its unions list; `document` keeps the authored document (`to_json`).
- `compile`: each entry against a bundle pruned to what it reaches; the validator lives in its
  `ComponentDef`/`FunctionDef`. A component's document is closed by a root
  `unevaluatedProperties: false` beside its `$ref`. `shape`: `ComponentShape`.
- `walk`: the schema walker slots and props share, behind a `Visitor` (the leaf of a common type,
  where it sits); iterative, memoized, within the expansion caps.
- `slots`: each component's `ChildSlot`s (Decision 70), paths to `ComponentId`/`Child` (one id)
  or `ChildList` (ids or a template). A slot under an unsupported keyword or in a recursive
  `$def` is a `CatalogError`; the envelope `id` is never a slot.
- `props`: each component's `PropSpec`s (Decision 121): `Binding(DynType)` for a `Dynamic*` ref,
  `Child`, `Children`, `Action`, `Checks` (`Checkable`'s `checks`), then `Plain` for every other
  property; a kind under an unsupported keyword is `Plain`.
- `validation_schema`, `flatten`: the output-only schema in upstream's flattened shape.
- `validate`: `validate_located` checks an instance: depth, nodes, calls, reserved `@` keys,
  envelope keys removed, its validator, then each nested call in its own catalog else the
  surface default (via `CatalogLookup`): exists, not `agentOnly`, matches the function's
  validator; `@index` as `IndexSystemFunction`. `Located` sets the report (first or all, up to
  16 details), unknown catalogs (identifiers only or `CatalogNotFound`) and unknown elements
  (under all, an unknown component also gets a `/component` `INVALID_VALUE` detail), and
  undeclared properties (the closing violation, counted only once the schema passes); error
  paths are JSON Pointers into the component. `validate_component`: first, identifiers, strict.
- `validate_args`: `FunctionDef::validate_args` fills the `default`s of a function's `args`
  schema at every depth (`properties`, `items`, `prefixItems`, `allOf`, `$ref`; no parent is invented)
  before the required check, then checks it; the validator compiles on first use (`OnceLock`);
  no `args` schema accepts any object; the error is the first violation, escaped.
- `defaults`: the walker behind `validate_args` and `missing_argument`: it fills a schema's `default`s
  and finds a property's; a `$ref` cycle is refused at load, so it ends.
- `derive`: a new-id catalog from a `Derivation` (duplicate names rejected, changed unions
  regenerated).
- `set`: `CatalogSet`, catalogs by id in id order; a duplicate id is a `CatalogError`; it is the
  processor's `CatalogLookup`.
