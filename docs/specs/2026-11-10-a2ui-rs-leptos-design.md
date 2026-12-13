# a2ui-rs: a generic A2UI v1.0 runtime and Leptos renderer — design

Task: t-1544. Status: approved design, implemented by Plans 1 to 6.

> **Superseded by Plan 6** (`docs/specs/2026-12-07-a2ui-rs-plan-6-design.md`, decisions 131 to
> 150 in `docs/adr/2026-12-13-leptos-renderer.md`) for everything about `a2ui-leptos`. Section 2's
> runtime is as built through Plan 5; where this text and the rows below disagree, the rows win.
>
> | Old design item | As built (Plan 6) |
> |---|---|
> | `A2uiHost` with `StoredValue` and a `Trigger` per component and per data path | `Host`: one `RwSignal` per `NodeId`, written from the `ChangeSet`; the runtime's `Watchers` do the dependency work (decision 131). |
> | `ComponentRenderer`, `NodeCtx`, `RendererRegistry` over raw components | `RendererRegistry` of `RenderFn`s over a `NodeCtx` of resolved `Prop`s; a renderer never reads a path or the data model (decision 132). |
> | `processor.gesture` | A renderer's control calls `NodeCtx::invoke(property, user_activation)`; a host calls `Host::invoke_with(.., user_activation)`, `false` for a programmatic call. |
> | `<Surface host id/>` | `Host::mount_surface(surface, parent)`, returning `Result<UnmountHandle, Error>`. |
> | Semantic HTML, `a2ui-<component>` classes, `data-variant`, structural.css | Kept; classes and variants from closed sets (decision 138). |
> | Modal focus handling | Native `dialog` behaviour (decision 144). |
> | wasm-bindgen-test in headless Chrome | Kept, with the gate and driver rules of decision 143. |
> | `examples/gallery` built with Trunk | Dropped: the full-surface conformance test is the smoke (decision 149). |
> | Unspecified accessibility | In scope, shipped with each component (decisions 137, 144). |
> | `Cyclic` node state | Absent: Decision 71 refuses cycles before storage (decisions 120, 135). |

## Context and goal

Oku's UI renders A2UI surfaces with `@a2ui/react` + `@a2ui/web_core` (protocol v0.9). The long-term
direction is a Leptos UI. No Leptos A2UI renderer exists, and the Rust A2UI crates surveyed on
2026-11-10 do not fit as a core: `a2ui`/`a2ui-base` (0.3.x, June 2026, depends on `thiserror` and
`chrono`, wasm unverified, no verified catalog registry), `car-a2ui` (server-side store, pulls
`tokio`), `fenestra-a2ui` and `a2ui-dioxus`/`a2ui-egui`/`a2ui-tui` (tied to their GUI toolkit).
Upstream (github.com/a2ui-project/a2ui, Apache-2.0) is now at protocol **v1.0** and ships a
language-neutral YAML conformance suite with no Rust harness. `@a2ui/react` 0.15.0 has no v1.0
renderer; only `@a2ui/web_core` (since 0.12) supports v1.0.

Goal: a **generic, reusable** Rust implementation of the A2UI v1.0 renderer side, in a **separate
repository**, with a Leptos renderer. Oku adopts it later, migrating to v1.0 and to Leptos-rendered
surfaces in one step (separate spec).

## Decisions

- Generic library, not Oku-specific; Oku's catalog becomes a separate crate plugged in later.
- Separate repository `a2ui-rs` (working name), license MIT OR Apache-2.0.
- Protocol v1.0 only (no v0.9/v0.8). Oku migrates when it adopts the Leptos renderer; no throwaway
  React v1.0 adapter.
- Architecture A: a framework-free core exposing path/component subscriptions; Leptos maps them to
  signals. Rejected: core on `reactive_graph` (ties the core to Leptos, conformance needs a
  reactive runtime) and a single crate (core not reusable, conformance coupled to rendering).
- Crate names checked free on crates.io (2026-11-10): `a2ui-runtime`, `a2ui-leptos`,
  `a2ui-conformance` (`a2ui-core` is taken); check `a2ui-catalog-basic` before the first publish.

## 1. Scope and repository layout

Cargo workspace; upstream `specification/v1_0`, `catalogs/basic/v1` and `conformance/` vendored by
`vendor/sync.sh` (a sparse clone copying only those directories; `git subtree` would pull every
upstream SDK) at a pinned commit recorded in `vendor/UPSTREAM`. The directories
copied also include `catalogs/mcp/v1` and `catalogs/vegachart/v1`, which the catalog suite
names. `vendor/sync.sh` further copies upstream's `LICENSE` (and its `NOTICE`, as `NOTICE-A2UI`,
when it exists) beside the schemas the runtime embeds, since a crate cannot include files outside
its directory.

| Crate | Published | Role |
|---|---|---|
| `a2ui-runtime` | yes | Full renderer-side v1.0 protocol, pure Rust |
| `a2ui-catalog-basic` | yes | Basic catalog (18 components) data + 14 functions, pure Rust |
| `a2ui-leptos` | yes | Leptos 0.8 CSR surface, renderer trait, basic catalog rendering |
| `a2ui-conformance` | no | YAML conformance harness over `a2ui-runtime` |

`a2ui-runtime` covers: the six agent→renderer messages (`createSurface`, `updateComponents`,
`updateDataModel`, `deleteSurface`, `callRendererFunction`, `agentFunctionResponse`) and the four
renderer→agent ones (`action`, `callAgentFunction`, `rendererFunctionResponse`, `error`); surface
lifecycle with buffering until `root` exists and integrity errors; the data model (JSON Pointer,
relative paths, `@index`, two-way writes); `@path`/`@call` expressions and `formatString`; the
function registry with `allowedCallers`, `requiresUserActivation` and local/agent routing; `checks`
and the guarded regex subset; catalog loading and validation (`allowedParents`/`allowedChildren`,
inline catalogs); `sendDataModel`; subscriptions.

Out of scope for 0.1: v0.9/v0.8, SSR/hydration, the per-framework `adapter_conformance` suite, the
agent side.

## 2. `a2ui-runtime` internals

It builds for wasm32-unknown-unknown; running needs a JS host (getrandom `wasm_js`).

One concept per module:

- `message`: hand-built types `AgentMessage` / `RendererMessage`, read after JSON Schema
  validation (Decision 49 of Plan 3a; no serde); `"version": "1.0"` checked on read.
- `pointer`: RFC 6901 JSON Pointer and relative-path resolution against a template scope.
- `data`: `DataModel` over `serde_json::Value`; get/set/delete with missing-path creation; every
  write returns the paths it touched.
- `evaluate`: an `Evaluator` resolves literals, `@path` and `@call` in a `Scope` into an
  `Evaluation` (value and errors); a failed binding yields `null` plus one classified error,
  siblings keep rendering (plan 4a, Decision 97). One evaluation runs at most 10 000 calls and
  template parts, and one interpolation writes at most 1 MiB of text (plan 4a, Decision 98).
- `function`: `FunctionRegistry` binds implementations, `Fn(&Args, &mut CallContext) ->
  Result<Value>`, to the
  functions of the catalogs the host loaded, sharing each catalog, never copying it. It describes
  no function itself: the return type, `allowedCallers` (`AllowedCallers`),
  `requiresUserActivation` and argument validator are the catalog's `FunctionDef`, read through
  `Catalog::function`. A call runs locally when an implementation is registered (`@` functions
  always), else goes to the agent as `callAgentFunction`, schema-only declarations included;
  `AllowedCallers` and `requires_user_activation()` gate both routes. A catalog the agent sends
  never rebinds or loosens a host implementation (Plan 2b, Decision 40).
- `validator`: catalog `pattern`s compile with `jsonschema`'s linear engine (128 KiB size and DFA
  limits, look-around refused, a per-catalog pattern cap); the `regex` function runs the A2UI
  dialect on a bounded, linear (backward-pass) VM (`regex` module); the runtime never runs an
  unbounded backtracking regex (plan 4a, Decision 97).
- `catalog`: catalog loading and validation (no allowed top-level key list, since upstream
  accepts `theme`, catalog-level `metadata` and vendor keys; restricted `$ref` targets never
  fetched; reserved `Surface` name; size and depth caps; parent/child rules); a surface's
  `CatalogSet`.
- `surface`: `Surface` = id → component map (JSON objects; the resolved `Node` tree is Plan 5's,
  read through `MessageProcessor::root` and `node`), catalog id (no default), `sendDataModel`,
  metadata, `DataModel`; buffering until `root` exists only under `allow_missing_root`.
- `processor`: `MessageProcessor::new(CatalogSet, Arc<dyn Clock>)` (the clock is required),
  `handle(&msg) -> Result<Outcome, Error>`, `handle_with_activation(&msg, bool)` (the user
  activation an inbound `callRendererFunction` runs under) and `handle_batch` (stops at the first
  error, stamped with its `message_index`); a refused message changes nothing, an oversized data
  model write is undone. `StateLimits` cap surfaces (64), components (10 000 per surface and per
  message), data model nodes (100 000) and calls waiting for the agent. `Outcome { outbound,
  settled, errors }` (`merge`) carries every effect as data; `changes: ChangeSet` (nodes, data paths,
  surfaces) joins it. No I/O, no async: transport belongs to the application. Agent calls:
  `call_agent(surface, id, &call, timeout_ms)`, `cancel_surface_calls`, `dispose`, `expire()` and
  `next_deadline_ms()`
  (the host calls `expire` when the deadline comes), and `evaluate_reactive(surface, value, Pass)`
  resolving a binding, sending the calls no catalog implements to the agent and sharing them.
  User input goes through `dispatch_action(surface, component, action, ActionScope, Gesture)`;
  `gesture(...)` is its user-activated form.
- `action`: `Action::parse` (event or function call), `ActionScope`, `Gesture` (`user_activation`,
  `extensions`). A run goes one step at a time, stopping at the first failing step; an event's
  `context` entries run in document order, one call to the agent at a time (Plan 4b).
- `subscribe`: `ChangeSet` (surfaces created and deleted, nodes created, updated and destroyed, data
  paths changed) and `Watchers` mapping paths/components to subscriber ids; a path change notifies ancestors and
  descendants.

Errors: opaque Snafu `Error` with a backtrace in every variant, exposing `code() -> ErrorCode` (the
A2UI codes: `VALIDATION_FAILED`, `UNALLOWED_PARENT`, `UNALLOWED_CHILD`, `INTEGRITY_ERROR`,
`INVALID_FUNCTION_CALL`, `EXPRESSION_ERROR`, `EXECUTION_ERROR`, `CATALOG_NOT_FOUND`, and the
`DATA_ERROR` and `CATALOG_ERROR` the conformance suites expect; `UNKNOWN_FUNCTION` is the agent's
reply, which the renderer reads, not one it raises; a `#[non_exhaustive]` enum that gains each code
with the first error raising it, and a code per stage, plan 2b Decision 34) and
`category()` matching the harness taxonomy (`Parse`, `Validation`, `Integrity`, `Recursion`,
`Catalog`, `Data`, `Expression`, `State`, `Compilation`). `Display` is English for logs; the
application localizes from the code. Input an error quotes (paths, names, `$ref`s, schema
messages) is escaped and capped when the error is built: controls, format characters (`Cf`: bidi,
zero-width, tags) and line separators become Rust escapes, and a value past 512 input characters
keeps its head and tail around an elision marker. Runtime wording around such values is never
capped, so the runtime's own fixed text always survives; it is composed only from literals and
capped values, which the compiler checks (no `String` reaches it). A third-party message quoted
whole (a `jsonschema` violation) can lose wording from its middle. Quotes and backslashes are
kept, so literal `\n` text reads like an escape: that misleads within one line, never forges one.

Dependencies: `serde`, `serde_json`, `snafu`, `nom` (the A2UI regex dialect), `unicode-ident`,
`percent-encoding`, and `jsonschema` (default features off: no HTTP or file `$ref` resolution;
patterns on the linear `regex` engine; builds offline). The published v1.0 schemas are the
runtime's models: it embeds `common_types.json` and `agent_to_renderer.json` and validates
against them. No `tokio`, no randomness in any result; the clock is injected (action
timestamps). On wasm32, `jsonschema` brings `wasm-bindgen` through `getrandom`, which seeds its
hash maps; that is the only path (`just deps` checks it) and no outcome depends on it.

## 3. `a2ui-catalog-basic` and `a2ui-leptos`

`a2ui-catalog-basic`: upstream basic `catalog.json` embedded with `include_str!` and loaded through
`a2ui-runtime::catalog`; the functions `required`, `regex`, `length`, `numeric`, `email`,
`formatString`, `formatNumber`, `formatCurrency`, `formatDate`, `pluralize`, `openUrl`, `and`,
`or`, `not`. Locale formatting takes an injected `Locale` (no ICU by default, optional `icu`
feature); `openUrl` delegates to an injected `UrlOpener`. It depends on `time` for `formatDate`
(plan 4a, Decision 97).

`a2ui-leptos`:

- `A2uiHost` owns the `MessageProcessor` in a `StoredValue`; `handle(msg)` applies it, passes
  `outbound` to the application's `on_outbound` callback and fires the signals named by the
  `ChangeSet`.
- One `Trigger` per subscribed component and observed path, created lazily on first render and
  released on unmount (`on_cleanup` unregisters it from `Watchers`).
- `<Surface host id/>` renders the implicit `Surface` then `root`; a missing component renders an
  `a2ui-placeholder`.
- `trait ComponentRenderer { fn render(&self, ctx: NodeCtx) -> AnyView }`, where `NodeCtx` offers
  `prop::<T>(name) -> Signal<T>`, `child(id)`, `children()`, `write(path, value)`, `fire(action)`.
  A `RendererRegistry` keys renderers by `(catalogId, component)`; custom catalogs (Oku's) plug in
  the same way.
- Basic catalog rendering: semantic HTML, `a2ui-<component>` classes and `data-variant`, no theme;
  optional `structural.css` for layout only. Accessibility: labels tied to inputs, `role`/`aria-*`
  for Tabs and Modal, focus management in Modal. Video and AudioPlayer use native elements.
- Clicks and submits go through `processor.gesture`, giving `openUrl` real user activation.

Dependencies: `leptos` 0.8 (CSR), `web-sys` (Modal focus only).

## 4. Testing, conformance, CI

- Unit tests in sibling `x_tests.rs`, speculoos, rstest tables, names `unit_scenario_result`, one
  behavior per test; `insta` snapshots for outbound `RendererMessage`s.
- `a2ui-conformance`: one nextest case per YAML case (`libtest-mimic`, since `datatest-stable`
  gives one test per file), parsed with `serde_yaml_ng`; strict key checks as the upstream harness
  guide requires; writes upstream's executed-case manifest on demand; loads catalogs through the
  public API, runs the action
  (`process_messages`, `validate`, `resolve_nodes`, `evaluate_function`,
  `parse_expression_template`, `handle_rpc`, `get_renderer_capabilities`, data-model ops),
  normalizes to JSON and compares `expect`/`expectError`, mapping `category()` to the harness
  categories. `skips.toml` lists `SKIP_TEST_NAMES` with a reason each; an unmatched skip fails the
  run. Catalog loading is relaxed outside `CatalogError` cases, as in the reference harnesses.
  Target: every v1.0 `core/*` case passes at 0.1; the only skips left are cases declaring another
  protocol version or whose catalog declares none (upstream's default is v0.9) (the
  version-neutral `data_model`, `resolve_path`, `parse_expression_template`
  run whatever version they declare) and the two adapter suites, which `a2ui-leptos` runs in the
  browser. Any other remaining skip blocks the release.
- Delivery: seven plans following the upstream harness stages (C1 data model and expressions; C2
  catalogs and schemas, with `a2ui-catalog-basic` holding the catalog document; C2b the
  `validationSchema` flattening matching upstream's goldens (the theme written as an open
  `$defs.theme`, `$ref`s into `#/theme` pointed there; a non-string `instructions`, a `theme`
  that is no schema or one beside a `$defs.theme`, a `$ref` inside a component or function,
  one naming neither the theme nor an entry, and one that does not name a schema (an object or
  a boolean) in the validation schema are refused at load); C3 validation and processing; C4
  functions/actions/RPC, adding the basic functions to `a2ui-catalog-basic`; C5 node resolution
  and timing; then `a2ui-leptos`); each plan is written when the previous lands.
- Leptos: `wasm-bindgen-test` in headless Chrome — mount `<Surface>` on message streams, check the
  DOM, check that only subscribed components re-render (counted by a test hook), check unmount.
  `examples/gallery` (Trunk) shows every basic component from the upstream fixtures.
- CI (GitHub Actions = `just ci`): fmt, clippy `-D warnings`, nextest, `cargo build --target
  wasm32-unknown-unknown` for `a2ui-runtime` and `a2ui-leptos`, headless wasm tests, `cargo audit`,
  `cargo deny` (licenses), `just package` (both libraries packaged and built, plan 2b, Decision
  25); `just msrv` builds and tests on `rust-version` (plan 2b, Decision 20). Releases through release-plz, workspace at 0.1.0.

## 5. AGENTS.md carried over

The new repository's root `AGENTS.md` takes Oku's generic rules, each re-sourced to this spec:

- Snafu errors, a backtrace in every variant, opaque public types.
- No `unwrap`/`expect` outside tests, no silent fallback hiding a bug.
- Aim for 500-line files, never above 1000; split by concept.
- Sibling `x_tests.rs` tests, speculoos, rstest, `unit_scenario_result` names, regression tests in
  `tests/regressions/issue_NNNN_topic.rs`; tempfile for temp dirs.
- Versions in `workspace.dependencies` with `.workspace = true`; never `thiserror` or `chrono`.
- `#[expect(..., reason)]` over `#[allow]`; no dead code.
- Document every pub item and module, first sentence under 15 words; `ARCHITECTURE.md` per crate,
  at most 50 lines, current.
- Conventional Commits; `just check` / `just test` / `just ci` / `just wasm`.

New rules specific to the library:

- Errors carry stable A2UI codes; the library never localizes (no Fluent).
- `a2ui-runtime` has no direct Leptos, wasm-bindgen, async-runtime or I/O dependency
  (`wasm-bindgen` reaches it only through `jsonschema`'s `getrandom`, see §2).
- Vendored upstream files are updated only through `vendor/sync.sh`, which rewrites
  `vendor/UPSTREAM`.

Oku-only rules (Loro, Typst, OpenDAL storage, Fluent, the duplicated `CATALOG_ID`) stay in Oku.

## Follow-up sub-projects (separate specs)

- **Oku migration**: emit v1.0 from `oku-slides-a2ui`/`oku-slides-session`, port the Oku catalog
  (`Receipt`, `Timeline`, `Prompt`, `ListTable`, `ChartData`, `TableData`, `RichTextField`, …) to an
  `oku-slides-a2ui-leptos` crate, mount Leptos surfaces in the React UI.
- **Rich text editing**: evaluate `taino-edit` (Leptos WYSIWYG, 0.3) for the markdown fields
  (`TextEditor`, `RichTextField`); it needs a custom mark for `==highlight=={n}` and must keep the
  lossless markdown round trip. It does not replace CodeMirror for `TypstEditor` (code editing).
- **Parsing**: replace Lezer with Rust parsers. For Typst, prefer `typst-syntax` (pure Rust, the
  compiler's grammar, already in `Cargo.lock`) over tree-sitter-typst. For Oku's inline markdown
  subset, a Rust parser shared with `runs_to_markdown` (`oku-slides-session/src/inline.rs`) beats
  tree-sitter-markdown, which would need a grammar fork for `==…==` and a C runtime on
  `wasm32-unknown-unknown` (arborium sysroot or c2rust fork).
