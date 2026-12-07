# a2ui-rs Plan 6: the `a2ui-leptos` crate (design)

Date: 2026-12-07. Parent task: t-2027. Status: draft for owner review.
Builds on: Plan 5 design (`2026-12-06-a2ui-rs-plan-5-design.md`, section "What Plan 6 calls").
Supersedes, in part: `2026-11-10-a2ui-rs-leptos-design.md` (see "What this supersedes").

## Intent

`a2ui-leptos` is a Leptos client-side-rendered (CSR) renderer for the basic catalog. It maps the
Plan 5 runtime output (a `Node`/`Prop` tree, `Outcome.changes`, `take_changes`) onto Leptos
signals and DOM. It resolves nothing itself: every value it shows is a `Prop` the runtime already
resolved, and every user gesture goes back through `write` or `invoke`.

## Goals

- G1. One reactive signal per `NodeId`, driven only by the `ChangeSet` of each message, write,
  settle and timer. No per-path subscription code exists in the crate.
- G2. All 18 basic components render as semantic HTML, with identity preserved across updates
  (keyed by `NodeId`), and unmounted without leaks.
- G3. Two-way binding for the input components goes through `MessageProcessor::write`.
- G4. Buttons and other actions go through `MessageProcessor::invoke`, with the real user gesture.
- G5. Accessibility is part of this plan: `accessibility` attributes (label, description, live,
  hidden), implicit labels from visible text, keyboard operation, focus management for Modal.
- G6. The conformance runners for `adapter_conformance.yaml` and `accessibility.yaml` run through
  cargo and clear the matching `[actions]` skips in `crates/a2ui-conformance/skips.toml`.
- G7. The new dependency tree passes `cargo deny` and `cargo audit` with documented, minimal
  policy changes, and the workspace MSRV does not move.

## Non-goals

- Server-side rendering and hydration. CSR only (Open question 3).
- A theming system. The v1.0 theme is dropped by the runtime (case
  `v10_theme_dropped_in_permissive_mode_renders_like_none`); the crate ships structural CSS only.
- Catalogs other than the basic catalog. A registry hook exists (T6) so a host can add renderers,
  but no second catalog is shipped.
- A JS or TS toolchain of any kind (oku rule: Rust only). No npm, no bun, no node.
- Re-implementing resolution, bindings, checks, function calls or action contexts.

## Anti-goals

- No `Trigger` per path, no `Watchers` mirror in the renderer.
- No shim for a runtime gap: a gap is a runtime task (T0-T2), not a workaround in the renderer.
- No fallback rendering that hides an error: unknown and cyclic nodes render a visible,
  non-layout-occupying placeholder, as the adapter case requires.

## Constraints

- AGENTS.md rules: snafu errors, no `unwrap`/`expect` in production code, side-by-side
  `_tests.rs`, 500-line target and 1000-line hard limit, `#[expect]` over `#[allow]`.
- `a2ui-runtime` takes no leptos, wasm-bindgen or web-sys dependency (the `just deps` rule stays).
- ADR-015: complete or deleted, no shims.
- License: the crate is Apache-2.0 only like `a2ui-catalog-basic` (Open question 14 for the
  workspace dual-license question).

## What this supersedes

The 2026-11-10 design was written before Plans 4a to 5. Reconciliation:

| Old design item | Plan 6 |
|---|---|
| `A2uiHost` with `StoredValue` and a `Trigger` per component and per data path | Superseded. One `RwSignal` per `NodeId`, written from the `ChangeSet`. The runtime's internal `Watchers` do the dependency work. |
| `ComponentRenderer`, `NodeCtx`, `RendererRegistry` over raw components | Kept in spirit, retyped over `Node`/`Prop`. Renderers receive resolved props, never a path (T6). |
| `processor.gesture` | Superseded by `invoke` and, for programmatic calls, the T1 gesture parameter. |
| Semantic HTML, `a2ui-<component>` classes, `data-variant`, structural.css | Kept. |
| Modal focus handling | Kept and specified under accessibility (T11). |
| wasm-bindgen-test in headless Chrome | Kept, driven by `wasm-bindgen-test-runner` (already installed) plus a webdriver (Open question 9). |
| `examples/gallery` built with Trunk | Not in Plan 6 (Open question 10). |
| Unspecified accessibility | In scope (G5). |

## Constraint found while probing: the runtime refuses `accessibility`

A probe (a `MessageProcessor` with `with_nodes(true)` and the basic catalog) shows that a component
carrying `accessibility` is rejected with `SchemaViolation: Unevaluated properties are not allowed
('accessibility' was unexpected)` at `/components/0/accessibility`, while `metadata` is accepted.
The vendored basic catalog does not mix in `ComponentCommon`, and the runtime closes component
schemas. The accessibility suite and the accessibility adapter case therefore cannot pass today.
T0 fixes this in the runtime (envelope key, resolved reactively, typed `Node.accessibility`).

A second gap: `MessageProcessor::invoke` always uses `Gesture::user()`. The adapter case
`user_activation_gated_function_gesture_vs_programmatic` needs a `userActivation: false` call
(T1).

A third, to be confirmed in T2: the runtime has no cyclic node state (Plan 5 decision 120), while
`fallback_states_unknown_type_and_cyclic_diagnostics` expects `state: "cyclic"` and a
`CYCLIC_REFERENCE` error.

## Design

### Host and signals

```text
MessageProcessor (StoredValue<Arc-free, single-threaded in the CSR arena>)
   |  handle / write / invoke / settle / expire / dispose_surface
   v
Outcome.changes: ChangeSet
   |  apply_changes(&mut NodeTable)
   v
NodeTable: HashMap<NodeId, RwSignal<NodeView>>   (Created inserts, Updated sets, Destroyed removes)
   |
   v
<NodeFrame id> reads its signal; children are a keyed <For each=child_ids key=|id| *id>
```

- The host owns the processor in a `StoredValue` and exposes `Host::handle(message)`,
  `Host::write(...)`, `Host::invoke(...)`. Each call runs the processor method, then applies the
  returned `ChangeSet` inside one `batch`, so one message causes one DOM pass.
- `NodeView` is the plain data copied out of a `Node` (props, metadata, validation, accessibility,
  state). A signal holds it whole; renderers derive fine-grained `Memo`s from it where it matters
  (for example the text of a `Text`).
- Created: allocate a signal, insert it. Destroyed: remove it (the keyed `<For>` has already
  removed the view; Plan 5 guarantees a destroyed `NodeId` is never reused, so a stale signal can
  never be addressed). Updated: set the signal.
- Identity: a type change under the same component id is a Destroyed plus a Created with a new
  `NodeId` in the runtime, so the keyed `<For>` replaces the DOM subtree and view state resets
  (adapter case `type_change_under_same_id_resets_view_state`).
- Recursion: `NodeFrame` returns `AnyView`, so a component can render its children without a
  recursive type.
- Teardown: `mount_to` returns an `UnmountHandle`. Dropping it, or `dispose_surface`, removes the
  DOM and the signals. `expectActiveSubscriptions: 0` is asserted by counting live `NodeTable`
  entries plus effects owned by the surface owner (T13).

### Timers

The runtime exposes `expire()` and `next_deadline_ms()`. The host schedules one
`set_timeout` for the next deadline after every call and reschedules on each change. The timer
handle is owned by the host so unmount cancels it. No polling loop.

### Actions and bindings

- Input components (TextField, CheckBox, ChoicePicker, Slider, DateTimeInput) read a `Prop` and,
  when it is bound, call `Host::write(surface, path, value)` on input events. The resulting
  `ChangeSet` updates the dependents; the input itself updates through its own signal, so there is
  no feedback loop and no local copy of the value.
- Button: `click` calls `Host::invoke(surface, node_id)` with the user gesture. A function-call
  action may require user activation; a non-user call is T1.
- Outbound messages (actions, errors, function responses) are returned in `Outcome`; the host
  hands them to a user callback (`on_outbound`). The crate never opens a network connection.

### Rendering, per component

All output is semantic HTML with the class `a2ui-<component>` and `data-variant` where the catalog
has a variant. Layout components (Row, Column, List, Card) are flex containers in structural CSS.

| Component | Element and notes |
|---|---|
| Text | `p`, or `h1` to `h5`/`span` by `variant` |
| Image, Video, AudioPlayer | `img` with `alt`, `video controls`, `audio controls` |
| Icon | `span` with an `aria-hidden` glyph and, when named, an accessible name |
| Row, Column, List, Card, Divider | `div`, `div`, `ul/li`, `section`, `hr` |
| Tabs | `role=tablist`, `role=tab`, `role=tabpanel`; arrow-key navigation |
| Modal | `dialog` opened with `show_modal`; focus trap and return (T11) |
| Button | `button` with the child as content |
| TextField, CheckBox, ChoicePicker, Slider, DateTimeInput | `input` or `textarea`, `input type=checkbox`, `select`/radio group, `input type=range`, `input type=date|time|datetime-local`, each with a `label` |

### Validation display

`Node.validation` carries `CheckResult`s (error, warning). An error check sets `aria-invalid`
and, per the adapter case `validation_results_error_disables_warning_allows`, disables the
action control while a warning does not. Messages render in an element referenced by
`aria-describedby`.

### Accessibility

- `label` becomes `aria-label` (or `aria-labelledby` when a visible label exists), `description`
  becomes `aria-describedby` on a hidden-from-layout description element, `live` becomes
  `aria-live` (`off`, `polite`, `assertive`), `hidden` becomes the `hidden` attribute plus
  `aria-hidden`.
- Implicit label: a Button without an explicit label is named by the visible text of its child
  Text; an explicit label overrides (adapter case
  `accessibility_attributes_and_implicit_label_override`).
- Keyboard: every action is a native `button`/`input`; Tabs use roving tabindex; Modal traps focus
  and returns it to the opener on close.
- Verification: `accessibility.yaml` uses axe-core rules, which are JavaScript and unavailable.
  Plan 6 ships a small Rust attribute checker (`a11y_check`) that implements the rule subset the
  six cases exercise (accessible name present, valid `aria-*` values, no hidden-but-focusable,
  label association). Rules it does not implement are listed in `skips.toml` with the reason
  "axe-core rule, JS only" (Open question 8).

### Errors and fallbacks

- Unknown component type: a `span.a2ui-fallback` with `data-state="unknown-type"`, not occupying
  layout (`hidden`), plus the runtime's `UNKNOWN_COMPONENT_TYPE` outbound error.
- Cyclic reference: `data-state="cyclic"` likewise, depending on T2.
- Renderer errors are `snafu` variants of one opaque `Error`, never panics.

### Dependencies, license, MSRV

Measured with `cargo metadata --filter-platform wasm32-unknown-unknown` on a probe crate
depending on `leptos =0.8.23` (feature `csr`) and `wasm-bindgen-test 0.3.80`:

- 181 packages in the wasm tree (192 in the lock).
- Licenses are overwhelmingly MIT, MIT OR Apache-2.0, Unicode-3.0 and Zlib, which `deny.toml`
  already allows. Two are not allowed today: `xxhash-rust 0.8.21` (BSL-1.0, via `server_fn` and
  `leptos`) and `base16 0.2.1` (CC0-1.0, via `wasm_split_macros`). `cargo deny check licenses`
  fails on exactly those two (plus the probe's own missing license). Plan 6 adds both to the
  allow list in T3 (Open question 5) rather than excluding them.
- `cargo audit` on the probe lock reports no vulnerability and one warning: `paste 1.0.15`
  unmaintained (RUSTSEC-2024-0436, a proc-macro pulled by `either_of` and `tachys`). T3 records an
  ignore with the reason, in the form `deny.toml` already uses.
- Duplicates: `thiserror` 1.0.69 and 2.0.21, and `getrandom 0.4.4` (via `uuid`, used only by the
  `leptos_macro` proc-macro, so host-only) next to the workspace's `getrandom 0.3.4`. `deny.toml`
  `multiple-versions` handling is checked in T3.
- MSRV: `leptos 0.8.23` declares `rust-version = 1.88`, equal to the workspace MSRV, so no bump.
  `leptos 0.9.0-rc2` also declares 1.88 but is a release candidate (Open question 1).
- The `just msrv`, `minimal-versions` and fuzz-lock flows (`scripts/fuzz_lock.py`) gain the new
  crate in T3; a Leptos version bump never moves them silently.
- Tooling present locally: `cargo-deny`, `cargo-audit`, `cargo-nextest`,
  `wasm-bindgen-test-runner`. Not present: `chromedriver`, `geckodriver` (T3 documents the
  install; CI uses `taiki-e/install-action`-style pinned installs).
- Full `cargo deny` and `cargo audit` runs on the real workspace are a T3 acceptance step; the
  numbers above are from the probe.

## Conformance

- `adapter_conformance.yaml`: 22 named cases in the vendored file. The `render_surface` action
  cases run in the browser through T13; the inventory table in the plan maps each case to a task.
  The skip entry `reason = "run by a2ui-leptos in the browser (Plan 6)"` is removed for the cases
  that pass; any case that cannot pass keeps a specific, reasoned skip.
- `accessibility.yaml`: 6 `accessibility_check` cases, run by T12 with the Rust checker.
- The shared harness in `a2ui-conformance` is reused to load YAML; the DOM comparison
  (`expectViewTree`, `occupiesLayout`, `state`) lives in `a2ui-leptos` test support.

## Decisions

Numbering continues after Plan 5 (130).

- 131. One signal per `NodeId`, driven by `ChangeSet`; the old `Trigger` model is dropped.
- 132. The renderer never reads the data model; it reads resolved `Prop`s only.
- 133. CSR only; Leptos feature `csr`, no `ssr`, no `hydrate`.
- 134. Leptos pinned exactly to the stable release (`=0.8.23` at drafting), bumped by a task.
- 135. Runtime gaps (`accessibility`, gesture, cyclic state) are fixed in `a2ui-runtime`, never
  worked around in the renderer.
- 136. A Rust attribute checker stands in for axe-core; unimplemented rules are explicit skips.
- 137. Accessibility ships with the components, not after them.

## Open questions for the owner

Each has a recommendation first, then alternatives.

1. Leptos version. Recommend `=0.8.23` stable (MIT, MSRV 1.88, no bump). Alternatives: 0.9.0-rc2
   (release candidate dated 2026-12-04, same MSRV; adopt after 0.9 is final); a range
   (`0.8`), rejected because it makes the dependency review unrepeatable.
2. Where the three runtime gaps are fixed. Recommend T0 to T2 inside this plan, before the
   crate. Alternatives: separate runtime plan (delays Plan 6 and splits review); renderer-side
   workarounds (violates ADR-015).
3. CSR only. Recommend CSR only now. Alternative: also SSR for string-based native tests; adds
   `ssr` features and a larger tree (Open question 9 covers testing instead).
4. Accessibility key. Recommend accepting `accessibility` as a runtime envelope key resolved
   reactively into `Node.accessibility`. Alternative: add `ComponentCommon` to the vendored
   catalog; rejected, it forks vendored files.
5. License policy for `xxhash-rust` (BSL-1.0) and `base16` (CC0-1.0). Recommend adding both
   SPDX ids to `deny.toml` `allow`, with a comment naming the crates. Alternative: per-crate
   `exceptions` entries scoped to those two crates (stricter, same effect today); or depend on a
   Leptos fork (rejected).
6. `paste` unmaintained advisory. Recommend an `ignore` entry in `deny.toml` and the audit
   config with the reason (proc-macro only, no runtime code). Alternative: wait for Leptos to
   drop it; blocks the plan.
7. Gesture for programmatic calls. Recommend `MessageProcessor::invoke_with(gesture)` (T1), with
   `invoke` keeping `Gesture::user()`. Alternative: the host calls `dispatch_action` directly;
   exposes more runtime internals.
8. axe-core stand-in. Recommend the Rust checker plus explicit skips for rules it does not
   implement. Alternative: skip the whole accessibility suite (violates G5); embed a JS engine
   (violates the Rust-only rule).
9. Browser test driver. Recommend `wasm-bindgen-test` with `wasm-bindgen-test-runner` and
   chromedriver installed through cargo-managed or CI install actions, plus native
   `leptos`-free unit tests for `apply_changes`. Alternative: SSR string tests only (cannot test
   focus or events).
10. Gallery example. Recommend deferring it to Plan 7 (a Rust-only `trunk` build is possible but
    adds a tool). Alternative: ship `examples/gallery` in T14.
11. Cyclic state. Recommend adding `NodeState::Cyclic` plus `CYCLIC_REFERENCE` in the runtime
    (T2) so the adapter case passes. Alternative: documented skip of that single case, keeping
    decision 120.
12. `Catalog` is not `Clone`. Recommend a `Catalog::basic()` style helper in
    `a2ui-catalog-basic` returning a fresh parsed `Catalog`. Alternative: hosts re-parse
    `CATALOG_JSON` (works today, repeated boilerplate).
13. Renderer extensibility. Recommend a `RendererRegistry` keyed by component name, shipped with
    the 18 basic renderers, so a host can override one. Alternative: a closed `match` (smaller,
    but no custom catalogs).
14. License of the new crate. Recommend Apache-2.0 only, like `a2ui-catalog-basic`. Alternative:
    the workspace MIT OR Apache-2.0 (Leptos is MIT, so both are compatible).
15. CSS. Recommend one structural stylesheet embedded as a `&'static str` that the host injects.
    Alternative: classes only, no stylesheet (breaks Row/Column layout).
16. Timers. Recommend a single `set_timeout` rescheduled after each call. Alternative:
    `requestAnimationFrame` polling (wasteful).
17. Outbound messages. Recommend one `on_outbound` callback taking the typed message.
    Alternative: a Leptos `Callback` per kind.
18. Crate name and release. Recommend `a2ui-leptos`, versioned with the workspace by
    release-plz. Alternative: independent versioning.
19. Per-component signal granularity. Recommend one `RwSignal<NodeView>` per node plus `Memo`s in
    renderers that need field-level reactivity. Alternative: one signal per prop (more
    allocations, no measured need).
