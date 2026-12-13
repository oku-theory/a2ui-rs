# a2ui-rs Plan 6: `a2ui-leptos` Implementation Plan

**Parent task:** t-2027.
**Design:** `docs/specs/2026-12-07-a2ui-rs-plan-6-design.md` (decisions 131 to 150; the open questions
for the owner are listed there and this plan assumes each recommendation).
**Rules:** AGENTS.md. TDD (RED, GREEN, REFACTOR). Side-by-side `_tests.rs`. snafu errors, no
`unwrap`/`expect` in production code. 500-line target, 1000-line hard limit. ADR-015: no shims,
no incomplete features. Rust only: no TS, JS, bun or npm; every test runs through cargo (the one
non-cargo binary is the webdriver, decision 143).

## Global Constraints

- `a2ui-runtime` gains no leptos, wasm-bindgen or web-sys dependency (`just deps`).
- Leptos `=0.8.23`, `default-features = false`, `features = ["csr"]`, declared in
  `[workspace.dependencies]` with `.workspace = true` in the crate (as `wasm-bindgen-test`);
  `[lints] workspace = true`; `license.workspace = true` (decisions 133, 134, 150).
- Each task ends with `just check` and `just test` green (native layer) and, from T4 on,
  `just browser-test` green, and one commit, `type(scope): subject (t-2027)`.
- Per-task rules: (a) every new assertion is mutation-verified at the production site (edit the
  working tree to break the guarded line, run, see RED, restore with `git checkout -- <file>`);
  (b) every component task carries its accessibility assertions and runs `a11y_check` (T9) in
  its RED tests; (c) every component task turns its conformance cases on; (d) every browser test
  asserts it ran (executed count, decision 143); (e) content-safety tests per sink land with the
  component that has the sink (decision 138).
- Commands: `just check`, `just test`, `just wasm`, `just msrv`, `just browser-test`,
  `just browser-test-tool`, `just ci`.
- Runtime gaps are fixed in the runtime (decision 135); the runtime tasks are a separate PR.

## Task graph

```text
Part A (runtime PR, lands and releases first, decision 148)
  T0 -> T1            accessibility key, then its reactive resolution
  T2                  invoke_with
  T3                  fresh_catalog() (Amendment 5)
Part B (the crate, against the released Part A)
  T4 -> T5            scaffold, then policy and gates
  T5 -> T6 -> T7      node table, then the conformance harness
  T7 -> T8            host            (needs T2 for invoke_with, T1 for watcher_count)
  T8 -> T9 -> T10     a11y checker, then NodeFrame and registry
  T10 -> T11 -> T12   structure, then List
  T10 -> T13 -> T14   text-like inputs, then choice-like inputs
  T10 + T8 -> T15 -> T16   Button and actions, then Tabs and Modal   (T15 needs T2)
  T10 -> T17          media and Icon
  T13 -> T18          validation display (needs TextField)
  all -> T19 -> T20   closing sweep, then docs
```

## Review Focus

- T0 to T3: schema closure and rejected unknown keys; gesture semantics; SemVer notes.
- T4 to T5: license exceptions and advisory policy diff, MSRV, CI and `just` wiring, driver pin.
- T6 to T8: no leak (signals and timers), keyed identity, one DOM pass per `ChangeSet`, queued
  re-entrancy, every `Outcome` part consumed.
- T9 to T18: renderers read `Prop`s only; every write and invoke goes through the host; content
  safety per sink; ARIA per component.
- T19: honesty of the skip list and the drift gate.

## Conformance inventory

`adapter_conformance.yaml` has 22 cases (one row each; the drift gate in T7 checks the count and
the names mechanically against the vendored file). `accessibility.yaml` has 6, below.

| # | Case | Task |
|---|---|---|
| 1 | tree_hierarchy_declared_order | T15 (uses Button) |
| 2 | single_message_v10_surface_render | T11 |
| 3 | progressive_arrival_placeholder_upgrade_in_place | T11 |
| 4 | dynamic_repeater_list_insert_delete_reorder_and_index | T12 |
| 5 | two_way_binding_control_write_updates_dependents | T13 |
| 6 | action_execution_event_vs_local_function_call | T15 |
| 7 | user_activation_gated_function_gesture_vs_programmatic | T15 (needs T2) |
| 8 | multi_catalog_mixed_surface_rendering | T11 (registry with a test catalog) |
| 9 | validation_results_error_disables_warning_allows | T18 |
| 10 | accessibility_attributes_and_implicit_label_override | T15 (needs T0, T1) |
| 11 | v10_theme_dropped_in_permissive_mode_renders_like_none | reasoned skip (T11): the runtime refuses a v1.0 `theme` while it reads the message, before any validation rule; dropping it is a runtime change |
| 12 | fallback_states_unknown_type_and_cyclic_diagnostics | reasoned skip (T19); unknown type tested in T10 |
| 13 | teardown_unmount_releases_subscriptions | T11 |
| 14 | delete_surface_unmounts_view | T11 |
| 15 | type_change_under_same_id_resets_view_state | T13 (uses TextField) |
| 16 | removed_components_release_subscriptions | T11 |
| 17 | two_way_binding_inputs_checkbox_choice_slider_datetime | T14 (with T13) |
| 18 | media_components_bind_url_and_name | T17 |
| 19 | tabs_switch_content | T16 |
| 20 | modal_open_shows_content | T16 |
| 21 | divider_and_slider_datetime_render | T13 (Slider, DateTimeInput) with Divider from T11 |
| 22 | agent_function_action_failure_reports_expression_error | T15 |

`accessibility.yaml` (6 `accessibility_check` cases, four axe rules: `button-name`,
`aria-valid-attr-value`, `aria-allowed-attr`, `aria-hidden-focus`). Each case is turned on by the
task that renders its components, and T19 confirms all six:

| Case | Task |
|---|---|
| test_accessibility_attributes_plumbing | T15 |
| test_accessibility_live_region_assertive | T11 |
| test_accessibility_hidden_subtree | T17 (needs Icon) |
| test_accessibility_implicit_label_inference | T15 |
| test_accessibility_interactive_roles_and_states | T14 (CheckBox, ChoicePicker, text input, Button needs T15, so T15 completes it) |
| test_accessibility_dynamic_label_and_hidden_binding | T15 |

## File Structure

```text
crates/a2ui-leptos/
  Cargo.toml  ARCHITECTURE.md  README.md  structural.css
  src/lib.rs  error.rs  host.rs  queue.rs  table.rs  view.rs  clock.rs  timers.rs  frame.rs
      registry.rs  url_policy.rs  a11y.rs  icons.rs  markdown.rs  opener.rs
  src/components/{text,layout,list,media,input,choice,button,tabs,modal,fallback}.rs  (+ _tests.rs each)
  tests/{adapter.rs,accessibility.rs,sinks.rs}
  tests/support/{mod.rs,snapshot.rs,a11y_check.rs,view_tree.rs,runner.rs,skips.toml,drift.rs}
```

`a11y_check`, the snapshot, the view-tree comparator and the runner live in `tests/support`, so the
published crate does not carry them.

## Tasks (Part A: runtime PR)

### T0. Runtime: accept `accessibility` as an envelope key, typed

Files: `crates/a2ui-runtime/src/{catalog/validate.rs,node/*}`, `crates/a2ui-runtime/ARCHITECTURE.md`,
tests side by side; `fuzz/` seeds for `fuzz_nodes`.

1. RED: a surface whose Button carries `accessibility: {label: "x", live: "polite"}` is accepted
   (no `SchemaViolation`); the same key on a component that is not from a catalog stays rejected;
   an unknown key inside `accessibility` is rejected with a typed error and its JSON pointer; an
   invalid `live` value is rejected with the pointer.
2. GREEN: add `accessibility` to `ENVELOPE` in `catalog/validate.rs` (beside `metadata`), validate
   its value against `common_types.json#/$defs/AccessibilityAttributes` (the closed sub-schema),
   and add a typed `Accessibility` (label, description, live, hidden) on `Node`, holding literals
   for now.
3. Round trip: add a fuzz seed with an `accessibility` object to `fuzz_nodes`; run the Plan 5
   topology and refresh incremental tests unchanged.
4. Mutation check: remove `accessibility` from `ENVELOPE` and see step 1 fail; remove the
   sub-schema validation and see the unknown-key test fail; restore.
5. Commit: `feat(runtime): accept accessibility on components (t-2027)`.

### T1. Runtime: resolve `accessibility` reactively

Files: `crates/a2ui-runtime/src/{node/*,processor/*}`, ARCHITECTURE.md, tests.

1. RED: `accessibility.label` bound to `{"@path": "/l"}` follows a `write` to `/l`: the node gets
   `NodeChange::Updated` naming `accessibility`; `description` and `hidden` likewise; a path
   outside the component's scope is not readable (a relative path resolves in the node's scope as
   every other prop).
2. GREEN: resolve `label`/`description` as `DynamicString`, `hidden` as `DynamicBoolean`, `live`
   as an enum; include `accessibility` in the `Updated` prop names and the refresh delta. Add
   `MessageProcessor::watcher_count()` (the runtime's own watcher count, used by
   `expectActiveSubscriptions`).
3. Mutation check: skip the accessibility refresh and see the dependents test fail.
4. SemVer: `just semver-checks` on a release-branch dry run; add the CHANGELOG note.
5. Commit: `feat(runtime): resolve accessibility reactively and count watchers (t-2027)`.

### T2. Runtime: invoke with an explicit user-activation flag

1. RED: `invoke_with(surface, node, "action", None, false)` on a Button whose action is a
   user-activation-gated function call (`open` in the test catalog, `openUrl` in the host) yields `EXECUTION_ERROR`; `invoke` on the same
   node succeeds; `options` extensions still report under `metadata.extensions` for both; an
   `@index` scope inside a template still resolves (the node's own index is used).
2. GREEN: add `invoke_with(surface, node, property, options, user_activation: bool)`; `invoke`
   delegates with `true` (the existing `Gesture::user()` path); the extensions compose through
   `Gesture::with_extensions` as before.
3. Mutation check: delegate `invoke_with` ignoring the flag and see RED.
4. Commit: `feat(runtime): invoke with an explicit user activation (t-2027)`.

### T3. Catalog: `fresh_catalog()` (was `Catalog::basic()`, see Amendment 5)

`Catalog` is not `Clone`, so each host would re-parse `CATALOG_JSON`.

1. RED: `Catalog::basic()` (or the crate's free function of that shape) returns a fresh parsed
   basic catalog; two calls give two independent catalogs.
2. GREEN: implement in `a2ui-catalog-basic`. 3. Commit:
   `feat(catalog-basic): a constructor for a fresh basic catalog (t-2027)`.

Part A ends with the runtime PR merged, released and the workspace versions bumped; Part B starts
from that release.

## Tasks (Part B: the crate)

### T4. Scaffold the crate

1. Add `crates/a2ui-leptos`: workspace dependencies (`leptos`, `wasm-bindgen-test`) in the root,
   `.workspace = true` in the crate, `[lints] workspace = true`, `license.workspace = true`,
   `rust-version = 1.88`, an `include` list, `ARCHITECTURE.md` (module map, under 50 lines) and a
   README stub. Wasm-only code gated on `cfg(target_arch = "wasm32")`.
2. Update `scripts/package_include_test.py` (`test_published_crates_are_the_two_libraries` becomes
   the three crates) and `release-plz.toml` for the new crate.
3. RED/GREEN: one `wasm_bindgen_test` that mounts an empty div and one native test.
4. Acceptance: native `cargo nextest run --workspace` still builds and passes; `just wasm` builds
   the crate.
5. Commit: `build(leptos): scaffold a2ui-leptos (t-2027)`.

### T5. Dependency policy, gates and measurements

1. `deny.toml`: `[licenses] exceptions` for `xxhash-rust` (BSL-1.0) and `base16` (CC0-1.0), with a
   comment naming each crate and why; no global allow (Open question 4). Run full
   `cargo deny check licenses sources` and `cargo audit --deny yanked` on the workspace; the
   failure criterion is a non-zero exit. Record the audit's `paste` warning and the measured
   package count in the commit body; re-run `just deps` under feature unification.
2. Confirm with `cargo tree -e normal -i xxhash-rust` and `-i getrandom` what
   `default-features = false` removes; set the `getrandom` wasm backend flag the lock requires.
3. Wire `just msrv`, `just msrv-resolved`, `just minimal-versions`, `scripts/fuzz_lock.py` and the
   CI jobs for the new crate.
4. Add `just browser-test-tool` (the runner version equals the locked `wasm-bindgen`) and
   `just browser-test` (decision 143: runner env, `CHROMEDRIVER`, timeout, driver check that fails
   with an install hint, executed-count check); put it in `just ci`; add the pinned
   `chromedriver` install to `ci.yml`; document the local install in AGENTS.md.
5. Measure the test bundle and a release wasm of an empty mount (uncompressed and gzip) and record
   them in the commit body; add the size check to `just wasm` once Open question 7 gives the
   budget (until then it prints and does not fail).
6. Acceptance (AGENTS.md dependency rule): `gh workflow run ci.yml --ref <branch>` and its result
   (all jobs, including `msrv-resolved` and `minimal-versions`) in the commit body or a PR note.
7. Commit: `build(leptos): dependency policy, driver and browser-test gate (t-2027)`.

### T6. `NodeTable`, `SignalStore`, `apply_changes`

1. RED (native, no DOM, a map-backed `SignalStore`): Created inserts, Updated sets only the named
   props, Destroyed removes and never resurrects an id; an Updated for an unknown id is a typed
   error.
2. GREEN: `NodeView`, `SignalStore`, `NodeTable` and `apply_changes`; the Leptos store is a thin
   wrapper; one `batch` per `ChangeSet` (browser test: a counted effect runs once for a
   multi-node change).
3. Commit: `feat(leptos): node table and change application (t-2027)`.

### T7. Conformance harness skeleton and drift gate

1. RED: native tests for the loader (`a2ui-conformance` gains `parse_str`, since wasm cannot read the
   filesystem; the vendored YAML is read with `include_str!`), the `expectViewTree` comparator
   (ids, `type`, `state`, `occupiesLayout`, `text`), the op enum
   (`process_messages`, `user_input`, `user_gesture`, `programmatic_invoke`, `unmount_surface`),
   and the drift gate: every one of the 22 case names and 6 accessibility case names is either
   registered as run or listed in `tests/support/skips.toml` with a reason, every entry names a
   real case, the YAML names no axe rule other than the four, and the counts equal 22 and 6.
2. GREEN: `tests/support/{runner,view_tree,skips,drift}`; the browser runner executes the ops and
   assertions listed in the design, each case initially a skip entry that a later task deletes.
3. Commit: `test(leptos): conformance harness and drift gate (t-2027)`.

### T8. Host, outcome routing, timers, clock, teardown

1. RED (native where possible): the `VecDeque` queue runs a re-entrant op once and in order, and a
   failed `try_update_value` is a typed error; `Outcome` routing sends `outbound`, `errors` (as
   error messages) and `settled`, and `Host::new` without `on_outbound` is a typed error; the
   timer arithmetic (clamp to `2^31 - 1`, `MIN_EXPIRE_INTERVAL_MS`, a past deadline with a
   `FixedClock` does not loop) is a pure function with native tests.
2. RED (browser): one `set_timeout` follows `next_deadline_ms()`; dropping the `Host` cancels it
   and calls `dispose`; `visibilitychange` runs `expire`; an agent function response through
   `handle` settles and applies the refreshed changes; a timed-out call is not re-asked inside the
   back-off window.
3. GREEN: `Host` (`StoredValue<MessageProcessor>`, `handle`, `write`, `invoke_with`, `expire`,
   `mount_surface`, `dispose_surface` plus `cancel_surface_calls`, `live_watchers`),
   `BrowserClock`, `BrowserUrlOpener`, `Host::new` taking `Catalog` and `BasicOptions` (opener
   defaulted to the browser's, locale overridable).
4. Browser: `delete_surface_unmounts_view` style teardown at the host level: unmounting a surface
   drops its table entries, and `live_watchers()` falls to zero; a stale signal set after unmount
   runs no effect.
5. Commit: `feat(leptos): host, outcome routing, timers and teardown (t-2027)`.

### T9. DOM snapshot and the Rust accessibility checker

1. RED (native): `a11y_check` over a hand-built `DomSnapshot` implements `button-name`,
   `aria-valid-attr-value`, `aria-allowed-attr`, `aria-hidden-focus`; for each rule a known-bad
   snapshot fails and a known-good passes (positive control); an unknown rule id is an error.
2. GREEN: the snapshot type, a DOM-to-snapshot serializer (browser), the checker. Document in the
   crate README what it does not verify (contrast, landmarks, heading order).
3. Mutation check: weaken each rule (skip one attribute test) and see its positive control fail.
4. Commit: `test(leptos): DOM snapshot and the accessibility checker (t-2027)`.

### T10. `NodeFrame`, keyed children, registry, fallbacks

1. RED (browser, with a test renderer registered through the registry): declared child order;
   keyed identity across an unrelated `Updated` (element identity and focus kept); `Pending`
   renders `span.a2ui-pending` and upgrades in place under the same `NodeId`; an unknown type
   renders the hidden fallback with `data-state="unknown-type"` and the outbound error; a renderer
   returning `Err` renders `data-state="render-error"` and reports through `on_error`.
2. GREEN: `NodeFrame` returning `AnyView`, a keyed `<For>` over child ids, the public
   `RendererRegistry` keyed by component name (override and second-catalog tests), `mount_surface`
   and `UnmountHandle`, `fallback.rs`, `inject_structural_css(nonce)`.
3. Commit: `feat(leptos): node frames, registry and fallbacks (t-2027)`.

### T11. Structure components: Text, Row, Column, Card, Divider

1. RED: per-component DOM tests with `a11y_check`; Text variant is a closed enum (a hostile
   `variant` renders as `body`); content-safety sink tests (`<script>`, `<img onerror>` in Text
   leave no node and set no flag); `accessibility` mapping (label, description via a
   visually-hidden element, live region present before its text changes, `hidden` with `inert`
   descendants); the structural CSS (focus-visible, forced-colors, reduced motion) is present.
2. Markdown (Open question 5, per the recommendation): the inline subset emits `strong`, `em`,
   `code`, `p`; no HTML, links or images.
3. Cases: 2, 3, 8, 11, 13, 14, 16, 21 (Divider part) and accessibility case
   `test_accessibility_live_region_assertive` turn on. `test_accessibility_hidden_subtree`
   waits for Icon (T17): without it the case renders a fallback and reports an error.
4. Commit: `feat(leptos): structure components (t-2027)`.

### T12. List and template repeaters

1. RED: list items insert, delete and reorder keeping element identity; `@index` reads through a
   prop; `ul/li` carry explicit `role="list"` and `role="listitem"`. Identity is by position: the
   runtime keys a template item by its data path (`/items/N`), so an insert or delete before an
   item hands its element to the next item's data (a focused input there loses focus). Keying by
   data needs an item key in the protocol; until then the renderer keeps each position's element.
2. GREEN: `list.rs`. Case 4 turns on. 3. Commit: `feat(leptos): list and repeaters (t-2027)`.

### T13. Text-like inputs: TextField, Slider, DateTimeInput

1. RED: an `input` event calls `Host::write` and dependents update; the control shows its signal's
   value; typing keeps focus and caret across the echo; IME composition defers the write; a coerced
   echo sets `value` only when it differs, and again when a type or a Slider's range changes or a
   write is refused, so the control never shows what the model does not hold; no other prop's
   change and no IME composition runs the echo, so a label update keeps a local edit and a model
   update keeps a composition; Slider carries
   `aria-valuetext` read from the control, so a clamped or snapped value reads true, and none
   while its value is unset (the native range still exposes its midpoint as aria-valuenow) (DateTimeInput
   does not: a `date`, `time` or `datetime-local` input has no ARIA role, so the attribute is not
   allowed on it); each control is named by its `<label for>`, an `accessibility.label` on the
   control itself winning, and described by the node's description; markup in a value or label
   is inert.
2. GREEN: bindings through `Host::write`. Cases 5, 15, 21 turn on. Found on the way: the runtime
   treated `format` as an annotation, so every DateTimeInput `min`/`max` failed the catalog's
   `oneOf` over `date`, `time` and `date-time`; `a2ui-runtime` now asserts formats. RFC 3339
   `time` and `date-time` carry a zone offset that `time` and `datetime-local` inputs cannot hold,
   so the control shows a value or bound's local part and writes its edit back in the model
   value's offset, seconds added; a date-only bound on a `datetime-local` control covers that
   whole day.
3. Commit: `feat(leptos): text-like inputs and two-way binding (t-2027)`.

### T14. Choice-like inputs: CheckBox, ChoicePicker

1. RED: checkbox boolean semantics; ChoicePicker single versus multiple (radio versus checkbox
   inputs inside a `fieldset` with a `legend`, a `radiogroup` when exclusive); writes go through
   the host, a literal value selects locally, a refused write shows the model again; `filterable`
   adds a search box named after the group that hides the options not containing its text.
   The runtime keeps an object position's untyped fields (an option's `value`) as plain props.
   A `datetime-local` write-back gains the zero seconds the browser drops, offset or not.
2. GREEN: `choice.rs`; the harness clicks checkboxes and radios and reads `role` and `checked`.
   Case 17 turns on.
3. Commit: `feat(leptos): checkbox and choice picker (t-2027)`.

### T15. Button, actions, `openUrl`

1. RED: a click raises the outbound action with its resolved context; a local function-call action
   runs; a failed agent function reports `EXPRESSION_ERROR` under its `functionCallId`; a gated
   function refuses a programmatic call with `EXPRESSION_ERROR` (needs T2; upstream's adapter
   case checks that code, so the runtime no longer turns the refusal into `EXECUTION_ERROR`); `openUrl` on a click reaches the opener with the user's
   activation and a refused scheme never navigates; Button naming (visible child text through
   `aria-labelledby`, explicit label wins, needs T0 and T1); the click, `Enter` and `Space` all
   activate.
2. GREEN: `button.rs`, `Host::invoke_with`, `on_outbound`, `Host::nodes` (on the runtime's
   `MessageProcessor::nodes_of`), `HostBuilder::functions` to bind the suite's `incrementCounter`
   (the conformance crate exports `test_catalog` and `bind_test_functions`); an `error` message
   names `functionCallId` before `surfaceId`. Cases 1, 6, 7, 10, 22 and the
   accessibility cases `attributes_plumbing`, `implicit_label_inference`,
   `dynamic_label_and_hidden_binding` and `interactive_roles_and_states` turn on.
3. Commit: `feat(leptos): button and actions (t-2027)`.

### T16. Tabs and Modal

1. RED: tab switching with `aria-selected`, `aria-controls`, `aria-labelledby` on the panel, roving
   `tabindex`, ArrowLeft/ArrowRight wrap, Home and End, a modified key left to the browser, a
   shrunk list selecting its last tab; Modal opens with `show_modal`, Escape, `cancel` and a
   click pressed on the backdrop close it, a drag out of the content does not, focus returns to the opener, a Destroyed-while-open
   closes first; a hostile tab title and dialog label are inert.
   The catalog gives Tabs no selection property and Modal no open property, so both states are
   the view's own: nothing is written back through the runtime, and no agent sees or sets them.
   The catalog has no dialog title either; the dialog is named by the Modal's
   `accessibility.label`.
2. GREEN: `tabs.rs`, `modal.rs`; the harness's `user_input` on a Tabs clicks the tab at the given
   index. Cases 19, 20 turn on.
3. Commit: `feat(leptos): tabs and modal (t-2027)`.

### T17. Media and Icon

1. RED: `UrlPolicy` native tests (the allowed and refused schemes, case and whitespace tricks,
   scheme-relative); browser tests: `javascript:` and `data:text/html` in `Image.url`,
   `Video.url` and `AudioPlayer.url` omit `src`, render `span.a2ui-blocked` and make no request;
   `referrerpolicy`, `loading`, `controls` set and `autoplay` never; Icon from the closed table,
   an unknown name and a hostile name render the fallback, `svgPath` grammar accepted and a
   malformed one rendered as the fallback; Icon has `role="img"` with a label or `aria-hidden`.
2. GREEN: `media.rs`, `url_policy.rs`, `icons.rs`. Case 18 and accessibility case
   `test_accessibility_hidden_subtree` turn on. The caption and track
   non-support is recorded in the README.
   As built: each node is a wrapper the frame names (`span.a2ui-image`, `span.a2ui-video`,
   `figure.a2ui-audio` captioned by its `description`, `span.a2ui-icon`), holding the media
   element or the blocked marker, so the frame's attributes never land on a replaced element.
   `referrerpolicy` is set on `img` only: `video` and `audio` have no such attribute, so the
   host's page referrer policy governs them. A refused `posterUrl` is omitted, the video stays.
   The catalog's Icon enum has 59 names, not the spec's 58; the glyphs are Material Icons
   (Apache-2.0). A literal that breaks the catalog schema (an unknown Icon name, a hostile
   `fit`) is refused by the runtime before rendering, so the renderer's fallback is reached by
   a malformed `svgPath` and by a bound `name`: the runtime does not resolve a `{"@path"}`
   name (it arrives as an object), a gap left to a runtime follow-up.
3. Commit: `feat(leptos): media components and icon (t-2027)`.

### T18. Validation display

1. RED: an error check sets `aria-invalid` and `aria-disabled` on the action control and the click
   does not invoke; a warning does neither; the message sits in a live region that exists before
   its text, referenced by `aria-describedby` and `aria-errormessage`.
2. GREEN: map `Node.validation`. Case 9 turns on.
   As built: the region is `span.a2ui-checks` (`aria-live=polite`), a sibling the frame renders
   after the node while it has checks, so a Button keeps one top element. It holds one
   `span.a2ui-check` per failed check (`data-severity`, `data-code`, the message); with none it
   carries `data-empty`, which the structural CSS takes out of the flow like visually hidden
   text, so an empty region adds no gap. `aria-describedby` names it while a check fails (with
   the description, when there is one); `aria-invalid` and `aria-errormessage` are set only on an
   error, on the TextField input or textarea, the Slider, the DateTimeInput, the CheckBox input
   and the ChoicePicker fieldset. The Button also gets `aria-invalid` with `aria-disabled`, never
   `disabled`, so it stays focusable and its message reachable.
   A hidden node has no region and names none, as it has no description.
3. Commit: `feat(leptos): checks and validation display (t-2027)`.

### T19. Closing sweep of the conformance suites

1. Run all 22 adapter cases and 6 accessibility cases; the only skip entry left in
   `tests/support/skips.toml` is case 12 with the Decision 71 reason; the drift gate passes.
2. Update only the reason text of the `[actions]` `render_surface` and `accessibility_check`
   entries in `crates/a2ui-conformance/skips.toml` to name the leptos suites, and pin it in
   `skips_tests.rs` (`actions_table_has_only_the_plan_5_and_6_entries`).
3. Add the end-to-end mount of the whole basic surface (every component) as the smoke test that
   replaces a gallery (decision 149).
   As built: two adapter entries stay skipped, not one: case 12 (Decision 71) and case 11
   (`v10_theme_dropped_in_permissive_mode_renders_like_none`), whose skip T11 already recorded
   (the runtime refuses a v1.0 `theme` before any validation rule; a runtime change). 20 of the
   22 adapter cases and all 6 accessibility cases run. The `[actions]` table has no Plan 5 entry
   left, so the existing `actions_table_pins_the_mark_of_what_removes_each_entry` gains the pin
   that both reasons name `a2ui-leptos's tests/browser.rs`, rather than a renamed test. The
   end-to-end mount is `tests/browser/surface.rs`: the set of rendered `data-component` values
   equals the catalog's component list, every node is `resolved`, the host reports no error and
   the page passes the axe subset.
4. Commit: `test(leptos): adapter and accessibility conformance complete (t-2027)`.

### T20. Docs and release

`ARCHITECTURE.md` brought current, README (usage, `Host` construction, URL policy, the page
`Referrer-Policy` video and audio follow, CSP, the unverified a11y rules, the caption note, the
Material Icons Apache-2.0 attribution), the AGENTS.md crate table, an ADR-style note for
decisions 131 to 150, the 2026-11-10 design banner (Plan 5 Task 13), the Plan 5 design note that
Cyclic stays absent, and a final dependency review that restates the measured numbers from T5.
Commit: `docs(leptos): architecture and usage (t-2027)`.

As built: the ADR-style note is `docs/adr/2026-12-13-leptos-renderer.md` (the repository's first
`docs/adr/`, named in AGENTS.md) and carries the dependency review. AGENTS.md has no crate table
(it points at the root README's crate map), so the `a2ui-leptos` row went into README.md. The
banner on the 2026-11-10 design carries the superseded rows, a `Cyclic` row included.

## Self-review

- Every Plan 5 output Plan 6 consumes is used and mapped to the real API in the design: `with_nodes`,
  `root`, `node`, `Node::prop`, `Outcome.{changes,outbound,settled,errors}`, `handle` (including
  agent function responses), `write`, `invoke_with`, `dispose_surface`, `cancel_surface_calls`,
  `dispose`, `expire` with the back-off, `next_deadline_ms`, validation. `take_changes` is not used.
- No task re-implements resolution. T0 to T3 are the only runtime and catalog edits and each has a
  RED test and a mutation check.
- The risk list: Leptos 0.9 final may change APIs (Q1); `chromedriver` availability in CI (Q6);
  the wasm size of the Leptos tree (Q7); the probe dependency numbers are re-measured in T5.

## Amendments

### Amendment 1: docs review (2026-12-07)

- Plan 5 decision 120 is amended by nothing: T2 (cyclic) is dropped after verifying that Decision 71
  refuses a cycle before storage; case 12 is a reasoned skip.
- Plan 5's "What Plan 6 calls" names `settle`, `dispose` and `gesture`; the real names are mapped in
  the design (`handle`, `dispose_surface` plus `dispose`, `invoke_with`).
- `[actions]` skips are not cleared (they are action-wide and the native runner has no handler);
  the leptos suites own a per-case list with a drift gate (T19).

### Amendment 2: T0 as built (2026-12-07)

- `accessibility` joins `ENVELOPE` in `catalog/validate.rs`, checked by its own validator on
  `AccessibilityAttributes`; its error path is the field from the component, such as
  `/accessibility/live`. A component whose schema declares `accessibility` (`ComponentCommon`)
  is still checked by that schema.
- The call walk no longer skips `accessibility` (a new `CALL_FREE` list): its `label`,
  `description` and `hidden` may be calls, and an unknown function there is refused.
- `Node.accessibility: Option<Accessibility>` (`label`, `description`, `live: Live`, `hidden`)
  holds the literals. A path or a call leaves its field `None` until T1 resolves it; that gap
  is T1's, not a fallback.
- As built after the final review: `NodeChange::Updated` gains `accessibility: bool`, the
  dedicated field the accepted plan called for. A change to the node's accessibility attributes
  sets it; `props` holds prop names only, so `node.prop(name)` works for every name in it. An
  earlier cut named `accessibility` among `props`; that is gone. A component declaring an
  `accessibility` property (the basic catalog's `ComponentCommon`) gets no prop for it (T1,
  Amendment 3): the node field is the one source and the flag the one signal.
- Mutation check of the dedicated field: forcing the flag to `false` in `node/delta.rs` fails 13
  accessibility tests, among them `node_accessibility_only_change_sets_the_field_and_leaves_props_empty`;
  restored.
- Mutation checks run: dropping `accessibility` from `ENVELOPE` fails 9 tests, neutering the
  sub-schema validation fails 6, dropping the `accessibility` naming in `node/delta.rs` fails 3.
- The `Node.accessibility` field, `Accessibility` and `Live` are public API additions: T1's
  SemVer check and CHANGELOG entry cover them. A rebound path or call is not reported as a
  change until T1 (see the `Node.accessibility` doc).
- The `fuzz_nodes` seed is generated by `scripts/fuzz_targets.py` (the corpus is gitignored),
  not a committed corpus file.

### Amendment 3: T1 as built (2026-12-07)

- `Builder::accessibility` (`node/accessibility.rs`) reads `label`, `description` and `hidden`
  through the same evaluator and scope as a prop (paths relative to the node's data path and
  item index), and adds what they read and the calls they ask for to the node's `Reads`, so the
  existing watch, refresh and settle paths refresh the node with no new mechanism. A call that
  waits or failed reads as `None`. `Updated` still compares `Node.accessibility` as a whole, so
  its `accessibility` flag (Amendment 2) covers a rebinding too. A `hidden` that is pending or
  failed reads `None`, which means not hidden: fail-open is deliberate (owner decision),
  because wrongly hiding content from assistive technology is worse than exposing it; pinned by
  `node_accessibility_failed_hidden_call_reads_as_not_hidden`.
  The resolved value has one source, the node field: `accessibility` is in the props walk's
  envelope (`catalog/props.rs`), so a catalog declaring it through `ComponentCommon` gets no
  raw `Plain` prop beside it. An unknown-type node resolves it too. A path that reads `null`
  (unset) reads as `None`, like a waiting or failed call, so a renderer never emits an empty
  label; other types are coerced like a prop's. Accessibility is evaluated before props, so for
  a node binding both, its calls are requested and its errors reported first.
- `Accessibility` keeps its `Option<String>`/`Option<bool>` fields; only their meaning changed
  (resolved, not literal), a doc change and no signature change.
- `MessageProcessor::watcher_count()` counts the data-path and array-shape registrations the node
  trees of every surface hold, one per read: a path two fields of a node read counts twice
  (T8's `expectActiveSubscriptions` compares against this). Pending calls are not counted: they are
  not watchers of the data model, and `expectActiveSubscriptions` needs the data listeners.
- SemVer and CHANGELOG: `just semver-checks` builds against crates.io releases and is a
  release-branch, disposable-machine job (AGENTS.md), so it is not run here. CHANGELOG.md is
  written by release-plz from the Conventional Commit subjects, so no hand entry is added; the
  public additions (`Node.accessibility` and `Accessibility` from T0, `watcher_count`) are named
  in the commit message. Whoever cuts the Part A release runs `just semver-checks` first; the
  resolved meaning of `Node.accessibility` is a behaviour change for T0 consumers.
- Mutation checks run: dropping the path reads of accessibility fails 4 tests, dropping its call
  reads fails 1, dropping the shape count from `watcher_count` fails 1. Run later (2026-12-08):
  skipping the accessibility comparison in `node/delta.rs` (so no refresh names it) fails 6 tests
  before fail-fast stops the run; restored. Not forgetting a node's old reads on
  a refresh (`tree.rs` `commit`) fails the test that drops accessibility bindings on update (count
  3, not 1); restored.

### Amendment 4: T2 as built (2026-12-07)

- `MessageProcessor::invoke_with(surface, node, property, options, user_activation)` holds the
  body of `invoke`; `invoke` delegates with `true`. A `false` activation builds
  `Gesture::default()`, so a function with `requiresUserActivation` fails with an
  `EXECUTION_ERROR` (`ErrorCode::ExecutionError`) naming it; `options` extensions and the node's `@index` scope are unchanged
  by the flag.
- The test catalog `t` of `nodes_tests.rs` gains a gated `open` function (a no-op) for the RED
  test.
- Mutation checks run: making `invoke_with` ignore the flag (`Gesture::user()` always) fails the
  gated-function test; delegating with `false` from `invoke` fails the same test's `clicked` step.
- SemVer: `invoke_with` is a public addition; the Part A release runs `just semver-checks`.

### Amendment 5: T3 as built (2026-12-08)

- The constructor is a free function, `a2ui_catalog_basic::fresh_catalog() -> Result<Catalog, Error>`,
  not `Catalog::basic()`: `Catalog` lives in `a2ui-runtime`, which must not depend on the basic
  catalog. The plan allowed "the crate's free function of that shape"; the name `fresh_catalog`
  keeps it apart from the shared `catalog()`.
- Each call parses `CATALOG_JSON` again and shares nothing with `catalog()` or another call. The
  conformance harness's `basic_set` (`handlers/functions.rs`) now uses it instead of parsing
  `CATALOG_JSON` itself.
- Mutation check: deliberately waived; the function is one call to `Catalog::parse`, and a
  mutant parsing another document fails `fresh_catalog_loads_the_published_document_with_its_id`.
- This closes Part A (T0 to T3). SemVer: `fresh_catalog` is a public addition; the release runs
  `just semver-checks`.

## Decisions

See the design document, decisions 131 to 150.
