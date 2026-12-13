# a2ui-rs Plan 6: the `a2ui-leptos` crate (design)

Date: 2026-12-07. Parent task: t-2027. Status: draft for owner review, amended after the docs review
(see "Review amendments").
Builds on: Plan 5 design (`2026-12-06-a2ui-rs-plan-5-design.md`, section "What Plan 6 calls").
Supersedes, in part: `2026-11-10-a2ui-rs-leptos-design.md` (see "What this supersedes").

## Intent

`a2ui-leptos` is a Leptos client-side-rendered (CSR) renderer for the basic catalog. It maps the
Plan 5 runtime output (a `Node`/`Prop` tree, `Outcome.changes`) onto Leptos signals and DOM. It
resolves nothing itself: every value it shows is a `Prop` the runtime already resolved, and every
user gesture goes back through `write` or `invoke`. Everything an agent sends is untrusted input:
the renderer treats it as data, never as markup, script or an unchecked URL (decision 138).

## Goals

- G1. One reactive signal per `NodeId`, driven only by the `ChangeSet` of each message, write,
  settle and timer. No per-path subscription code exists in the crate.
- G2. All 18 basic components render as semantic HTML, with identity preserved across updates
  (keyed by `NodeId`), and unmounted without leaks.
- G3. Two-way binding for the input components goes through `MessageProcessor::write`.
- G4. Buttons and other actions go through `MessageProcessor::invoke`, with the real user gesture.
- G5. Accessibility ships with each component (decision 137): `accessibility` attributes, implicit
  labels, keyboard operation, focus management for Modal, the four axe rules the suite names.
- G6. The adapter and accessibility conformance runners run through cargo, one runner per layer
  (native and browser), with a drift gate that every vendored case is run or reasoned-skipped.
- G7. The new dependency tree passes `cargo deny` and `cargo audit` with documented, minimal
  policy changes, and the workspace MSRV does not move.
- G8. Content safety: agent text is never markup, agent URLs are filtered, agent strings never pick
  an element, attribute name or class (decision 138).

## Non-goals

- Server-side rendering and hydration. CSR only (decision 133).
- A theming system. The v1.0 theme is dropped by the runtime (case
  `v10_theme_dropped_in_permissive_mode_renders_like_none`); the crate ships structural CSS only.
- Catalogs other than the basic catalog. The registry is public (decision 147) and tested with a
  second catalog, but no second catalog is shipped.
- A JS or TS toolchain of any kind (oku rule: Rust only). No npm, no bun, no node.
- Re-implementing resolution, bindings, checks, function calls or action contexts.
- i18n and RTL: text direction follows the document; the crate adds no direction logic.

## Anti-goals

- No `Trigger` per path, no `Watchers` mirror in the renderer.
- No shim for a runtime gap: a gap is a runtime task (T0 to T3), not a workaround in the renderer.
- No fallback rendering that hides an error: an unknown type renders a visible, non-layout-occupying
  placeholder, as the adapter case requires.

## Constraints

- AGENTS.md rules: snafu errors, no `unwrap`/`expect` in production code, side-by-side
  `_tests.rs`, 500-line target and 1000-line hard limit, `#[expect]` over `#[allow]`; dependency
  versions in `[workspace.dependencies]` used with `.workspace = true`; `[lints] workspace = true`;
  `ARCHITECTURE.md` (at most 50 lines) committed with the crate in T4 and kept current.
- `a2ui-runtime` takes no leptos, wasm-bindgen or web-sys dependency (the `just deps` rule stays).
- ADR-015: complete or deleted, no shims. The crate is licensed `MIT OR Apache-2.0`
  (`license.workspace = true`): it embeds no vendored Apache file (the conformance YAML is read by
  tests only), so it follows the workspace default rather than `a2ui-catalog-basic`'s Apache-2.0.
- `thiserror` stays banned as a direct dependency; its transitive presence through Leptos (1.x and
  2.x) is accepted, and the T5 review does not stall on it.

## What this supersedes

The 2026-11-10 design was written before Plans 4a to 5. Plan 5 Task 13 promised to edit it; T20
does so: its "Superseded by Plan 6" banner plus the rows below replace the old sections (lines 93,
103, 112 and the `Trigger` model), so one design stays authoritative.

| Old design item | Plan 6 |
|---|---|
| `A2uiHost` with `StoredValue` and a `Trigger` per component and per data path | Superseded. One signal per `NodeId`, written from the `ChangeSet`. The runtime's `Watchers` do the dependency work. |
| `ComponentRenderer`, `NodeCtx`, `RendererRegistry` over raw components | Kept in spirit, retyped over `Node`/`Prop`. Renderers receive resolved props, never a path. |
| `processor.gesture` | Superseded by `invoke` and, for a non-user call, `invoke_with` (T2). |
| Semantic HTML, `a2ui-<component>` classes, `data-variant`, structural.css | Kept; class and variant values come from closed sets (decision 138). |
| Modal focus handling | Kept; relies on native `dialog` behaviour (decision 144). |
| wasm-bindgen-test in headless Chrome | Kept, with the gate and driver rules of decision 143. |
| `examples/gallery` built with Trunk | Not in Plan 6 (decision 149). |
| Unspecified accessibility | In scope (G5). |

## Constraints found while probing the runtime

> Constraint 1 was resolved by T0: `accessibility` is now an envelope key (plan Amendment 2).

1. **`accessibility` is refused.** A component carrying `accessibility` is rejected with
   `SchemaViolation: Unevaluated properties are not allowed ('accessibility' was unexpected)`, while
   `metadata` is accepted. The vendored `common_types.json` already defines
   `ComponentCommon.accessibility` (`AccessibilityAttributes`: `label` and `description` as
   `DynamicString`, `live` as an enum, `hidden` as `DynamicBoolean`), but the basic catalog does not
   mix `ComponentCommon` in and the runtime closes component schemas. The envelope list lives in
   `catalog/validate.rs` (`ENVELOPE`: `id`, `component`, `catalogId`, `metadata`). T0 and T1 add
   the key there, with the sub-schema checked against `AccessibilityAttributes`.
2. **`invoke` always uses `Gesture::user()`.** The real signature is
   `invoke(surface, node, property, options: Option<Value>)`; `property` names the action prop (a
   Button's `action`) and `options` is the metadata envelope `{"extensions": {...}}`. The adapter
   case `user_activation_gated_function_gesture_vs_programmatic` needs `userActivation: false` on a
   Button's action. `handle_with_activation` is no substitute (it gates `callRendererFunction`
   messages, not an action prop), and `dispatch_action` cannot be used by a host because the
   template index of a `Node` is `pub(crate)` (`ActionScope` needs it for `@index`) and it does not
   drain changes. T2 adds `invoke_with(.., user_activation: bool)`; `invoke` delegates with `true`.
3. **No cyclic node state, and none is reachable.** Decision 71 refuses a cycle before storage
   (a `RecursionError` that rolls back the batch), so no revisited node ever exists; the adapter
   case `fallback_states_unknown_type_and_cyclic_diagnostics` sends such a cycle and expects a
   `state: "cyclic"` node and a `CYCLIC_REFERENCE` error. Plan 5 decision 120 and owner decision 2
   stand: no runtime change, and that single case is a reasoned skip in the leptos-side skip list
   (decision 146). The unknown-type half of the case is covered by a test of ours.

## Design

### Host and signals

```text
Host (one per mounted app; owns the processor, the NodeTable of every surface, one timer)
  processor: StoredValue<MessageProcessor>   (local, not Send: the CSR arena is single-threaded)
   |  handle / write / invoke_with / expire / dispose_surface / dispose
   v
Outcome { changes, outbound, settled, errors }
   |  1. copy: for each NodeChange, read the Node from processor.node(surface, id)
   |  2. apply_changes(&mut impl SignalStore)   inside one `batch`
   |  3. after the processor borrow is released: route outbound, errors, settled
   v
NodeTable: HashMap<NodeId, RwSignal<NodeView>>
   v
<NodeFrame id> reads its signal; children are a keyed <For each=child_ids key=|id| *id>
```

- The first mount reads `root(surface)` and `node(surface, id)` for every existing node
  (`with_nodes(true)` builds them at message time), so a late-mounted view needs no replay;
  afterwards only `ChangeSet`s apply. `NodeChange` carries ids and prop names only: `Created` and
  `Updated` copy the `Node` from the processor after the batch, and `Updated` copies just the named
  props. `NodeView` is the plain data copied out of a `Node` (props, metadata, validation,
  accessibility, state).
- `apply_changes` is generic over a `SignalStore` trait (get, insert, set, remove). The native test
  implements it with plain maps, so the Created/Updated/Destroyed rules run under `cargo nextest`
  with no reactive owner. The Leptos implementation is a thin wrapper. (`RwSignal` also works
  natively under an `Owner`; the trait seam keeps the rules test free of it.)
- Created: allocate a signal, insert it. Destroyed: remove it (Plan 5 guarantees a destroyed
  `NodeId` is never reused). Updated: set the signal. A `Pending` node (`kind` is `None`) renders a
  hidden placeholder `span.a2ui-pending` with `data-state="pending"`; when the component arrives,
  the runtime replaces the pending node (its kind and state never change under one `NodeId`:
  `node/delta.rs`): `Destroyed` plus `Created` with a new `NodeId`, and the parent's `Updated`
  names the prop that lists it, so the new element takes the placeholder's position (the case
  `progressive_arrival_placeholder_upgrade_in_place`; T11 checks what the case asserts of
  element identity, and surfaces a mismatch). A type change under one
  component id is Destroyed plus Created with a new `NodeId`, so view state resets
  (`type_change_under_same_id_resets_view_state`).
- Keys: the keyed `<For>` uses `NodeId`, never `instance_id`: a template item's identity is the
  runtime's, and `@index` is a prop the renderer reads, not a key.
- Granularity: a node's signal holds the whole `NodeView`, and renderers read fine-grained `Memo`s
  of it (a Text's string, an input's value) so an unrelated prop update does not recreate or
  re-focus DOM; a test pins element identity and focus across an unrelated `Updated`.
- Disposal order: `Destroyed` removes the table entry and the view in the same batch; a renderer
  reads a signal only through a handle that tolerates removal (`try_get`), so a keyed child that
  disposes in the same pass never reads a disposed signal.
- Recursion: `NodeFrame` returns `AnyView`, so a component renders its children without a
  recursive type.
- Surfaces: one `Host` per mounted app serves many surfaces; `mount_surface(id, element)` returns
  one `UnmountHandle` per surface. Dropping it, or a `deleteSurface` message, calls
  `dispose_surface` (per surface, which destroys the tree's nodes); dropping the `Host` itself
  calls `MessageProcessor::dispose` (every call in flight ends `CANCELLED`, later calls are refused
  `DISPOSED`) and cancels the timer. `dispose_surface` does not cancel the surface's pending calls
  (its doc says so): the host also calls `cancel_surface_calls(surface)`.
- Live subscriptions: the `expectActiveSubscriptions` assertion reads a test-only counter
  `Host::live_watchers()` backed by the runtime's own watcher count (a `pub` accessor on
  `MessageProcessor`, added with T1 as `watcher_count()`), plus the table size. Counting table
  entries alone is a proxy that would pass vacuously; the teardown tests assert the runtime count
  falls to zero. A Leptos-owner check complements it: after unmount, setting a stale signal must
  run no renderer effect.

### Re-entrancy (decision 139)

The processor sits behind `StoredValue::try_update_value`. The host never calls into the processor
from inside `apply_changes`, an effect run by it, or a callback it invokes. Every public call
(`handle`, `write`, `invoke`, `expire`, `dispose_surface`) is a method that pushes onto a
`VecDeque<Op>` when a call is already running and returns; the outermost call drains the queue to
empty, each op after the previous one's DOM pass. A DOM event fired by the DOM pass (for example
`dialog` `close` raised by `dispose_surface`, or an `input` event raised while a value is applied)
therefore queues rather than double-borrows. A failed `try_update_value` is a typed error, never a
panic. Tests: an op queued from an effect, from `on_outbound` and from a `close` event each run
once, in order, with no panic.

### Timers and clock (decisions 141, 142)

- `BrowserClock` implements the runtime `Clock` (`Debug + Send + Sync`, holds no JS handle): `now_ms`
  is `performance.timeOrigin + performance.now()` (monotonic, immune to wall-clock steps back) and
  `now_iso8601` is built from `Date`. Tests use `FixedClock`.
- One `set_timeout`, owned by the host, cancelled and rescheduled after every call, for
  `next_deadline_ms() - now`, clamped to `[0, 2^31 - 1]` ms. A deadline in the past fires at once,
  but `expire` passes that find a call due are at least `MIN_EXPIRE_INTERVAL_MS` (1000) apart (a
  pass with nothing due starts no back-off, so it delays no later timeout): a timed-out binding call
  is not cached by the runtime (Plan 4b), so re-evaluating immediately would ask the agent again in
  a hot loop. The host calls `expire` also on `visibilitychange` and before each `handle`, because a
  background tab throttles timers.
- Tests: a `FixedClock` past deadline does not loop; one timer exists after N calls; dropping the
  `Host` cancels it; a clamp test with a deadline beyond `2^31`.

### Outcome routing (decision 140)

`Outcome` is `{changes, outbound, settled, errors}`; the host consumes all four from every call:

| Part | Host behaviour |
|---|---|
| `changes` | `apply_changes` in one `batch` (one DOM pass per `ChangeSet`) |
| `outbound` | handed to `on_outbound(RendererMessage)` in order, after the DOM pass; the callback returns `()`: delivery is the caller's, and backpressure is out of scope (a caller wanting it queues on its side) |
| `errors` | each becomes a `RendererMessage::error` pushed to `on_outbound` (the runtime does not turn `outcome.errors` into outbound itself) and, with `on_error` set, also reported there; with no `on_outbound` set, `Host::new` is a typed error (no silent drop) |
| `settled` | an agent function response arrives through `Host::handle` (`agentFunctionResponse`); the runtime settles the call, refreshes bound nodes and returns their `changes`; `settled` is surfaced to an optional `on_settled` for logging, and the host re-applies nothing itself |

`call_agent` is the runtime's path for a binding's agent call; the host never calls it directly.
`RendererMessage::to_json` is the serialization the callback receives alongside the typed value.
`Gesture::with_extensions` is reached through `invoke`'s `options` (decision 140 below), and Plan
5's draft names map to the real API as follows:

| Plan 5 draft name | Real API the host calls |
|---|---|
| `settle` | none: settlement happens inside `handle` on an `agentFunctionResponse` |
| `dispose` | `dispose_surface(surface)` per surface plus `cancel_surface_calls`; `dispose()` on `Host` drop |
| `gesture` / `fire` | `invoke_with(surface, node, "action", options, true)` for a click, `false` for a programmatic call; `property` is the action prop's name (a Button's `action`), `options` is `{"extensions": {...}}` or `None` |
| `take_changes` | not used: every call returns `Outcome.changes` already drained |

Plan 5 decision 116 ("poll plus drain, no callbacks") governs the runtime; `on_outbound` is a host
callback the runtime never sees, invoked after the processor borrow is released (decision 139), so
it does not amend 116.

### Actions and bindings

- Input components (TextField, CheckBox, ChoicePicker, Slider, DateTimeInput) read a `Prop` and,
  when it is bound, call `Host::write(surface, node, property, value)` on input events (the real
  signature is `write(surface, node, property, value)`; the runtime resolves the bound path). The
  returned `ChangeSet` updates the dependents; the input shows its signal's value, so there is no
  feedback loop and no local copy. A coerced echo (the runtime stores a different value than typed)
  sets the control's `value` only when it differs from the DOM's, so the caret is not reset while
  typing; composition (`compositionstart`/`compositionend`) defers the write until `compositionend`.
- Button: `click` calls `Host::invoke_with(surface, node, "action", None, true)`.
- `openUrl` is a basic-catalog function that hands an allowed URL (scheme already checked by the
  catalog: http, https, mailto, tel) to the `UrlOpener` in `BasicOptions`, default `NoOpener`. The
  host therefore ships `BrowserUrlOpener` (a unit struct, so `Send + Sync` holds; it calls
  `window.open(url, "_blank", "noopener,noreferrer")` at call time, which a browser honours inside
  the click's user activation). `Host::new` takes the `Catalog` and `BasicOptions` (locale and
  opener); `BasicOptions::default()` is wrong for a browser, so the Host constructor builds the
  options with `BrowserUrlOpener` unless the caller overrides them. Without this, `openUrl`
  buttons would do nothing (ADR-015).

### Content safety (decision 138)

- Text content (Text, labels, placeholders, TextField values, dialog titles, `alt`, every
  `aria-*` string) reaches the DOM only as text nodes or as attribute values set with
  `set_attribute`. `inner_html`, `set_inner_html`, `dangerously_set_inner_html`, `insert_adjacent_html`
  and `Range::create_contextual_fragment` are forbidden; a native source-scan test (`just check`)
  fails on any of them in `src/`.
- Element names, attribute names, class names and `data-*` values come from closed `match`es. The
  Text `variant` is the catalog's enum (`caption`, `body`; a value outside it renders as `body`),
  `data-variant` carries only that enum, and no agent string is ever used as a class or attribute
  name.
- URL filter: `src` of Image, Video and AudioPlayer (and any `href` the crate emits) passes
  `UrlPolicy::check(&str)`: allowed are `http`, `https` and scheme-relative or path-relative
  references; refused are `javascript:`, `vbscript:`, `data:`, `file:`, `blob:` and every other
  scheme, matched case-insensitively after trimming ASCII whitespace and control characters (the
  browser's own URL parser is the second authority: the filter parses with `Url`/`web_sys::Url`
  and compares the scheme it yields, never a prefix). A refused URL omits `src` and renders
  `span.a2ui-blocked` (`data-state="blocked-url"`, hidden) and no network request is made. The host
  may narrow the policy (for example a same-origin host list, which also blocks tracking pixels)
  through `UrlPolicy`; widening beyond the closed scheme set is not offered.
- Images carry `referrerpolicy="no-referrer"`, `loading="lazy"` and `decoding="async"`. HTML
  gives `video` and `audio` no `referrerpolicy` attribute, so their requests follow the page's
  referrer policy: a host that must send no referrer sets `Referrer-Policy: no-referrer` (or the
  equivalent `meta`) on its page, as the README says. `autoplay` is never set (an agent cannot
  request it), `controls` always is, and any `<a>` the crate emits has `rel="noopener noreferrer"`.
  No `target` is set by the crate.
- Icon: the `name` is looked up in a closed table of the 59 catalog names to fixed SVG path data
  shipped in the crate; an unknown name renders the hidden fallback. The `{svgPath}` form sets only
  the `d` attribute of a `<path>` after a grammar check (path commands, numbers, separators; at most
  4096 characters); anything else renders the fallback. No agent string reaches `<svg>` markup.
- Text may carry simple Markdown per the catalog description (no HTML, images or links): see
  Open question 5 for what the crate does with it; whatever it chooses emits DOM nodes from a
  closed set, never HTML.
- Structural CSS is applied with a `<style>` element the host adds (`inject_structural_css`), taking
  an optional CSP nonce; a host that forbids inline styles links the same text as a `.css` file
  (Open question 8).
- Browser tests per sink (T12, T17, T11): a `javascript:` and a `data:text/html` URL in
  `Image.url`, `Video.url` and `AudioPlayer.url`; an `openUrl` call with a refused scheme (the
  catalog rejects it; the test pins that no navigation happens); `<script>` and `<img onerror>` in
  a Text, a label, a TextField value, a dialog title and an `alt`; hostile `variant` and Icon
  names. Each asserts that nothing executes (a global flag stays unset), the element tree has no
  injected node, and the attribute is absent.

### Rendering, per component

All output is semantic HTML with the class `a2ui-<component>` (a closed set) and `data-variant`
where the catalog has a variant. Layout components (Row, Column, List, Card) are flex containers in
structural CSS.

| Component | Element and notes |
|---|---|
| Text | `p` (`body`), `p` with `data-variant="caption"`; inline Markdown per Open question 5 |
| Image | `img`, `alt` from the component's `description` prop when the catalog has one, else `alt=""` (decorative) |
| Video, AudioPlayer | `video controls`, `audio controls`; the catalog has no captions or tracks prop, so none are rendered and `autoplay` is refused (WCAG 1.2 captions are the agent's content to supply as separate Text); the skip is listed in T17 |
| Icon | `svg` with `role="img"` and `aria-label` when the node has an accessible name, else `aria-hidden="true"`; glyph from the closed table |
| Row, Column, Card, Divider | `div`, `div`, `section`, `hr` |
| List | `ul/li` with explicit `role="list"` and `role="listitem"` (list-style reset drops the role in Safari) |
| Tabs | `role=tablist`, `role=tab`, `role=tabpanel` (see Accessibility) |
| Modal | `dialog` opened with `show_modal` (see Accessibility) |
| Button | `button type="button"` with the child as content |
| TextField | `input` or `textarea`, with a `label` |
| CheckBox | `input type=checkbox` with a `label` |
| ChoicePicker | `fieldset` with a `legend` and radio or checkbox inputs, or a `select` |
| Slider | `input type=range` with `aria-valuetext` |
| DateTimeInput | `input type=date`, `time` or `datetime-local` with `aria-valuetext` |

### Validation display

`Node.validation` carries `CheckResult`s (error, warning). An error check sets `aria-invalid`.
Per the adapter case `validation_results_error_disables_warning_allows`, an error check blocks the
action control. It does so with `aria-disabled="true"` plus the click handler refusing to invoke,
not the `disabled` attribute: a natively disabled button leaves the tab order and is not announced,
so the user could not learn why. The message renders in an element referenced by
`aria-describedby` (and `aria-errormessage` for the input), inside an `aria-live="polite"` region
that exists in the DOM before its text changes. A warning sets neither.

### Accessibility (decision 144)

- `label` becomes `aria-label` on the element itself. Precedence, one rule: an explicit
  `accessibility.label` wins over everything; otherwise a Button is named by its visible child
  Text through `aria-labelledby` pointing at that Text's element id; an input is named by its
  `<label for>`. A `Button` with both a visible text and `accessibility.label` therefore has only
  `aria-label` (the case `accessibility_attributes_and_implicit_label_override`).
- `description` becomes `aria-describedby` pointing at a visually-hidden element (the
  `.a2ui-visually-hidden` clip pattern in `structural.css`, never `hidden` or `display:none`,
  which would drop it from the accessibility tree).
- `live` becomes `aria-live` (`off`, `polite`, `assertive`). A live node keeps its element across
  content changes (identity under `Updated`), and the element exists before its text changes, so
  announcements are not lost to keyed replacement.
- `hidden` becomes the `hidden` attribute and `aria-hidden="true"`, and every focusable descendant
  gets `inert` (or the whole subtree does), so no hidden-but-focusable node exists
  (`aria-hidden-focus`).
- Generated ids (`aria-labelledby`, `aria-describedby`, `for`) are `a2ui-<surface-index>-<node-id>-<role>`
  built from the numeric `NodeId` and a per-host surface counter, so they are stable, unique across
  surfaces and cannot collide with an agent-supplied component id (which is never used as an id).
- Tabs: the tablist, tabs and panel follow the ARIA tabs pattern: `aria-selected`, `aria-controls`
  on each tab, `aria-labelledby` on the panel, roving `tabindex`, ArrowLeft/ArrowRight wrapping,
  Home and End, activation on focus (automatic activation).
- Modal: native `dialog.showModal()` supplies the inert background, focus placement and Escape;
  the crate adds only what the browser does not: the `cancel`/`close` event goes back through the
  runtime (a `write` to the node's open binding, or `dispose` of the open state), `aria-modal` is
  not set by hand (the native modal implies it), focus returns to the opener on close, and a
  Destroyed while open calls `close()` first so focus is restored. No manual focus trap competes
  with the native one.
- `structural.css` provides visible `:focus-visible` outlines, `forced-colors` support and a
  `prefers-reduced-motion: reduce` block that removes any transition it declares.
- Verification (decision 136): `accessibility.yaml` names exactly four axe rules across its six
  cases: `button-name`, `aria-valid-attr-value`, `aria-allowed-attr`, `aria-hidden-focus`. The Rust
  `a11y_check` implements those four over a `DomSnapshot` (a plain data tree of tag, attributes,
  text and children serialized from the rendered DOM in the browser, or built by hand natively), so
  it runs natively and against the real DOM. Any other rule id in the YAML makes the drift gate
  fail, so the skip list cannot silently grow. Each rule has positive controls: a known-bad
  snapshot per rule that must fail, and a mutation of the renderer's production attribute site
  that must turn its case RED. Unverified by this crate and said so in its README: colour contrast,
  landmark and heading-order rules (they need CSS the host owns).

### Errors and fallbacks

- Unknown component type: a `span.a2ui-fallback` with `data-state="unknown-type"`, `hidden` (it
  does not occupy layout), plus the runtime's `UNKNOWN_COMPONENT_TYPE` outbound error.
- Pending: `span.a2ui-pending`, see "Host and signals".
- A renderer that returns `Err` renders the same hidden fallback with `data-state="render-error"`
  and the error is reported through `on_error`; it never panics and never blanks the surface.
- Renderer errors are `snafu` variants of one opaque `Error`.

### Dependencies, license, MSRV

Measured with `cargo metadata --filter-platform wasm32-unknown-unknown` on a probe crate
depending on `leptos =0.8.23` (feature `csr`) and `wasm-bindgen-test 0.3.80`. These are probe
findings; T5 re-measures them on the real workspace and fixes budgets from the result.

- 181 packages in the wasm tree (192 in the lock). Licenses are overwhelmingly MIT, MIT OR
  Apache-2.0, Unicode-3.0 and Zlib, which `deny.toml` already allows. Two are not: `xxhash-rust
  0.8.21` (BSL-1.0, via `server_fn`) and `base16 0.2.1` (CC0-1.0, via `wasm_split_macros`).
  `server_fn` is a non-optional dependency of `leptos 0.8.23`, so `csr` always pulls it; the plan
  states the feature set explicitly (`default-features = false`, `features = ["csr"]`) and T5
  confirms with `cargo tree -e normal -i xxhash-rust` what that removes. Whether or not it trims
  anything, the policy answer is the same.
- The policy change is scoped, not global: `deny.toml` `[licenses] exceptions` entries for
  `xxhash-rust` (BSL-1.0) and `base16` (CC0-1.0), so a future BSL or CC0 crate is not silently
  admitted and the runtime and catalog crates keep today's allow list (Open question 4).
- `cargo audit` (CI runs `cargo audit --deny yanked`) does not fail on the `paste 1.0.15`
  unmaintained warning (RUSTSEC-2024-0436, a proc-macro pulled by `either_of` and `tachys`), and
  `deny.toml` has no `[advisories]` section, so no ignore is needed today. T5 records the warning
  in the commit body; an audit-config ignore with a review date is added only if the audit starts
  failing on it.
- Duplicates: `thiserror` 1.0.69 and 2.0.21 (accepted, transitive) and `getrandom 0.4.4` (via
  `uuid` in the `leptos_macro` proc-macro, host-only; T5 checks `cargo tree -e normal`) next to the
  workspace's `getrandom 0.3.4`. No gate runs `cargo deny bans`, so no `multiple-versions` rule is
  added; T5 checks `just minimal-versions` and `just msrv-resolved` pass with the new tree.
- `csr` enables the `getrandom` `wasm_js` backend; T5 sets the flag the lock requires for the
  wasm target and checks that native `cargo nextest run --workspace` still builds and runs: the
  crate's wasm-only code is gated on `cfg(target_arch = "wasm32")`, and its native tests cover
  only the DOM-free modules.
- MSRV: `leptos 0.8.23` declares `rust-version = 1.88`, equal to the workspace MSRV, so no bump.
  The crate takes Leptos `0.8` at the workspace's `1.88`; a move to `0.9` is detected by the pinned
  `=0.8.23` in `[workspace.dependencies]` (renovate raises it) and is a task, never silent
  (Open question 1).
- `wasm-bindgen-test 0.3.80` pins `wasm-bindgen =0.2.130`, which the base `Cargo.lock` holds.
  `wasm-bindgen-test-runner` must be exactly that version; `just browser-test-tool` fails when it
  is not (as `semver-checks-tool` does for its tool).
- A thinner alternative (raw `web-sys` plus the runtime's signals) was weighed: it drops the
  Leptos tree but re-implements keyed lists, effects and owner-based disposal that G1 and G2
  need. The older design chose Leptos; Open question 2 keeps the choice reviewable.
- Wasm size: T5 builds the test bundle and the release wasm of a mounted basic surface, records
  uncompressed and gzip sizes, and `just wasm` fails above the budget set from that measurement
  (Open question 7).
- Tooling not cargo-installable: `chromedriver` (Open question 6).

## Testing and gates (decision 143)

Three layers, so most assertions run without a browser:

1. Native, DOM-free, under `cargo nextest` (`just test`): `apply_changes` over a `SignalStore`,
   `UrlPolicy`, the closed-set mappers, the aria attribute mapping as pure functions returning
   attribute lists, `a11y_check` over a `DomSnapshot`, the YAML loader and `expectViewTree`
   comparator, the conformance drift gate, and the no-`inner_html` source scan.
2. Browser, `wasm-bindgen-test` in headless Chrome: events, focus, identity, DOM serialization to a
   `DomSnapshot`, the timer.
3. The conformance runner (adapter cases) drives layer 1's comparator against layer 2's DOM.

Gate rules (a skipped test tests nothing, and a missing driver must fail, never skip):

- `just browser-test` runs `cargo test --target wasm32-unknown-unknown -p a2ui-leptos` with
  `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner`, `CHROMEDRIVER` set,
  `WASM_BINDGEN_TEST_TIMEOUT` set, and a driver check that exits non-zero with an install hint
  when `chromedriver` is missing or its major version does not match Chrome. It also compares
  the runner's reported `N passed` with the count of `#[wasm_bindgen_test]` attributes in the
  crate, and fails on a mismatch (a silently skipped browser test).
- `just ci` becomes `audit check package test browser-test`; `just test` stays native and says in
  its output that `browser-test` is the other half. CI installs `chromedriver` from a pinned
  version (a pinned install action, recorded in `ci.yml`) and runs `browser-test`.
- `#[ignore]` is banned on a browser test (the source scan covers it).
- Fixtures: browser tests read the vendored YAML with `include_str!` from
  `vendor/a2ui/conformance/core/` and parse it with `a2ui-conformance`'s loader, which gains a
  `parse_str` entry (T7) since a wasm test cannot read the filesystem; no copy exists, so no sync
  check is needed.

## Conformance

- `adapter_conformance.yaml`: 22 named cases, listed one per row in the plan, and 6 in
  `accessibility.yaml`. The leptos runners run them in the browser with these ops: `process_messages`,
  `user_input`, `user_gesture`, `programmatic_invoke`, `unmount_surface`; and these assertions:
  `expectViewTree` (with `occupiesLayout` and `state`), `expectDataModel`, `expectActions`,
  `expectErrors`, `expectOutbound`, `expectThemeAbsent`, `expectAccessibilityTree`,
  `expectSameViewIdentity`, `expectNewViewIdentity`, `expectDisposedNodes`, `expectSurfaceRemoved`,
  `expectActiveSubscriptions`. The mapping to the DOM:

  | Assertion | Mechanism |
  |---|---|
  | `expectViewTree` | DOM walk to a `ViewTree` (id from `data-node`, type from `data-component`, `data-state`, computed `hidden` for `occupiesLayout`), compared natively |
  | `expectSameViewIdentity` / `expectNewViewIdentity` | the runner keeps the `Element` reference captured before the step and compares it with `is_same_node` after |
  | `expectDisposedNodes` | the runner records the element of each named node and asserts `is_connected()` is false and the table entry is gone |
  | `expectSurfaceRemoved` | the surface's mount element has no children and the table has no entry for the surface |
  | `expectActiveSubscriptions` | `Host::live_watchers()` (runtime watcher count plus table size), see "Host and signals" |
  | `expectAccessibilityTree` | built from the `DomSnapshot` with the same attribute mapping the renderer used |
  | `expectOutbound`, `expectErrors`, `expectActions`, `expectDataModel`, `expectThemeAbsent` | read from the outcome stream the host reported, the processor's data model, and the DOM |

- Skips. The `[actions] render_surface` and `accessibility_check` entries in
  `crates/a2ui-conformance/skips.toml` stay as the native runner's pointer (that runner has no
  `render_surface` handler, and an action-level skip covers every case of the action, so it cannot be
  cleared case by case). T19 changes only their reason text, to name the leptos suites, and pins
  that text in `skips_tests.rs` (`actions_table_has_only_the_plan_5_and_6_entries`). The leptos
  suites keep their own per-case skip list (`tests/support/skips.toml`) with a reason per entry; a
  drift gate asserts that every case name in both vendored files is run or listed there, and that
  every entry names a real case.
- The one reasoned skip is `fallback_states_unknown_type_and_cyclic_diagnostics` (the cycle is
  refused at message time, Decision 71, see "Constraints found while probing"). The
  `multi_catalog_mixed_surface_rendering` case runs: the registry is public API, and the test
  catalog `StatusBadge` from the case's inline `catalogs` is registered through it.

## Decisions

Numbering continues after Plan 5 (130).

- 131. One signal per `NodeId`, driven by `ChangeSet`; the old `Trigger` model is dropped.
- 132. The renderer never reads the data model; it reads resolved `Prop`s only.
- 133. CSR only; Leptos features `csr` with default features off, no `ssr`, no `hydrate`.
- 134. Leptos pinned exactly to the stable release (`=0.8.23` at drafting), bumped by a task.
- 135. Runtime gaps (`accessibility`, programmatic gesture) are fixed in `a2ui-runtime`, never
  worked around in the renderer. The cyclic gap does not exist (decision 120 stands).
- 136. A Rust attribute checker stands in for axe-core for the four rules the suite names; it is
  mutation-verified, and an unnamed rule id in the YAML fails the drift gate.
- 137. Accessibility ships with the components, not after them; the checker lands before them.
- 138. Content safety: text nodes only, closed element/attribute/class sets, a scheme allowlist for
  URLs, a closed Icon table, a source scan against `inner_html`, a browser test per sink.
- 139. Re-entrancy: calls queue while one runs; `on_outbound` runs after the processor borrow is
  released; the host never calls the processor from inside `apply_changes`.
- 140. The host consumes `changes`, `outbound`, `errors` and `settled` of every `Outcome`; the Plan 5
  draft names map to the real API in the table above.
- 141. One rescheduled `set_timeout` with a clamp, a minimum `expire` interval and
  `visibilitychange` handling.
- 142. `BrowserClock` is monotonic (`performance.timeOrigin + now()`).
- 143. Three test layers, a mandatory `just browser-test` in `just ci`, a pinned driver, a
  version-match check, an executed-count check, no `#[ignore]`.
- 144. Accessibility specifics: label precedence, hidden handling, Tabs keyboard model, native
  `dialog` behaviour, `aria-disabled` for blocked actions, live regions present before content,
  generated ids.
- 145. Browsers: current evergreen Chrome, Firefox and Safari (the `dialog` element and `inert`);
  no polyfill. The suite runs in headless Chrome.
- 146. The leptos suites own a per-case skip list with a drift gate; `skips.toml` actions stay as the
  native pointer.
- 147. The `RendererRegistry` is public API, tested by registering a second catalog.
- 148. Runtime changes (T0 to T3) land first as their own PR and release; the crate depends on the
  released version.
- 149. No gallery in Plan 6; the full-surface conformance suite is the end-to-end smoke.
- 150. The crate is `MIT OR Apache-2.0`, versioned with the workspace by release-plz.

## Review amendments (docs review, 2026-12-07)

Findings applied: a content-safety decision and tests (138); the Plan 5 call table reconciled with
the real API (140, `invoke_with`, `dispose` versus `dispose_surface`, `settled`, `errors`,
`call_agent`); T2 (cyclic state) dropped after verifying Decision 71; runtime tasks split and made
a separate PR (148); accessibility moved into each component task with the checker first (137,
144); the conformance runner built early; the dependency policy narrowed to per-crate exceptions;
the driver and gate made explicit (143); re-entrancy, timers, clock and teardown specified
(139, 141, 142); `openUrl` supported by `BrowserUrlOpener`; questions that the design already
decided removed from the owner list.

## Owner decisions (2026-12-07)

The owner accepted every recommendation below as written: Leptos `=0.8.23`; Leptos over a thin
`web-sys` renderer; T0 to T3 land as a separate runtime PR and a published release first (the
owner gave the go to publish it); per-crate license exceptions; the in-crate inline Markdown
subset; `chromedriver` pinned and mandatory in `just ci`; a gzip size budget set in T5 with 15
percent headroom (the measured number goes back to the owner); `inject_structural_css(nonce)`
plus the exported constant; `http`, `https` and relative media by default, narrowed by
`UrlPolicy`. Tickets: T0 to T20 are t-2101 to t-2121.

## Questions the owner answered

Each had a recommendation first, then alternatives; the recommendation was taken in every case.

1. Leptos version. Recommend `=0.8.23` stable (MIT, MSRV 1.88, no bump). Alternatives: 0.9.0-rc2
   (release candidate, same MSRV; adopt after 0.9 is final); a range (`0.8`), rejected because it
   makes the dependency review unrepeatable.
2. Framework. Recommend Leptos (keyed lists, effects and disposal for free; 181-package wasm
   tree). Alternative: a thin `web-sys` renderer over the runtime's own signals (far smaller tree
   and no license exceptions, but this plan re-implements keyed diffing and owner-based
   disposal).
3. How the runtime changes land. Recommend a separate runtime PR and release first (T0 to T3, a
   "Plan 5.1": `NodeChange::Updated` gains a field and `MessageProcessor` gains `invoke_with` and
   `watcher_count`, so `just semver-checks` and a CHANGELOG entry apply), then the crate against the
   published version. Alternative: one branch (faster, but reviewers see a public API break and a
   renderer together).
4. License-policy scope for `xxhash-rust` (BSL-1.0) and `base16` (CC0-1.0). Recommend per-crate
   `[licenses] exceptions` entries for those two crates. Alternative: a global `allow` of both ids
   (simpler, but admits any future BSL or CC0 crate for every workspace crate).
5. Markdown in Text. Recommend a small in-crate parser for the inline subset (`**bold**`,
   `*italic*`, `` `code` ``, blank-line paragraphs) emitting `strong`, `em`, `code`, `p` DOM nodes,
   no dependency, no links, images or HTML. Alternatives: `pulldown-cmark` with a closed element
   filter (full subset, one more dependency); render the string as plain text and document that
   Markdown markers show literally (smallest, but ignores the catalog's described behaviour).
6. Browser test driver. Recommend `chromedriver` pinned in CI, mandatory in `just ci`, with
   `just browser-test` failing loudly when it is absent. Alternative: `geckodriver` and Firefox
   (the same shape, slower startup); a developer without a driver then cannot run the browser
   half locally, which the plan accepts.
7. Wasm size budget. Recommend measuring in T5 and setting the gzip budget there with 15 percent
   headroom, enforced by `just wasm`. Alternative: no budget (lets the Leptos tree grow
   unnoticed). The number is the owner's call once measured.
   Decided 2026-12-12: T5 measured 32,350 gzipped bytes; the owner set the budget at 40,000.
8. Structural CSS delivery under a strict CSP. Recommend `inject_structural_css(nonce: Option<&str>)`
   adding a `<style>` element, plus the same text exported as a constant for hosts that link a
   `.css` file. Alternative: only the constant (hosts always supply the CSS; no inline style at
   all, one more step for every host).
9. Remote media by default. Recommend allowing `http`, `https` and relative `src` (decision 138)
   with the `UrlPolicy` host hook to narrow it. Alternative: relative and same-origin only by
   default (blocks tracking pixels and remote loads unless the host opts in, but a typical agent
   UI shows remote images and would render placeholders).
