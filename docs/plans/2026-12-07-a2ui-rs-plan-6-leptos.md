# a2ui-rs Plan 6: `a2ui-leptos` Implementation Plan

**Parent task:** t-2027.
**Design:** `docs/specs/2026-12-07-a2ui-rs-plan-6-design.md` (decisions 131 to 137, open questions
for the owner are listed there; this plan assumes each recommendation).
**Rules:** AGENTS.md. TDD (RED, GREEN, REFACTOR). Side-by-side `_tests.rs`. snafu errors, no
`unwrap`/`expect` in production code. 500-line target, 1000-line hard limit. ADR-015: no shims,
no incomplete features. Rust only: no TS, JS, bun or npm; every test runs through cargo.

## Global Constraints

- `a2ui-runtime` gains no leptos, wasm-bindgen or web-sys dependency (`just deps`).
- Leptos pinned `=0.8.23` with feature `csr` only (Q1, decisions 133, 134).
- Each task ends with `just check` green and one commit, `type(scope): subject (t-2027)`.
- Commands: `just check`, `just test`, `just wasm`, `just msrv`, `just ci`. Browser tests:
  `cargo test --target wasm32-unknown-unknown -p a2ui-leptos` through `wasm-bindgen-test-runner`.
- Runtime gaps are fixed in the runtime (decision 135).

## Review Focus

- T0 to T2: schema closure and the typed accessibility field; gesture semantics; cyclic state.
- T3: license and advisory policy diff, MSRV, CI and `just` wiring.
- T4 to T5: no leak (signals and timers), keyed identity, one DOM pass per `ChangeSet`.
- T6 to T10: renderers read `Prop`s only; every write and invoke goes through the host.
- T11 to T12: ARIA correctness; honesty of the skip list.

## Conformance inventory

`adapter_conformance.yaml` (22 cases in the vendored file; exact per-action counts confirmed in T13).

| Case | Task |
|---|---|
| tree_hierarchy_declared_order | T5 |
| single_message_v10_surface_render | T5 |
| progressive_arrival_placeholder_upgrade_in_place | T5 |
| dynamic_repeater_list_insert_delete_reorder_and_index | T6 |
| two_way_binding_control_write_updates_dependents | T7 |
| two_way_binding_inputs_checkbox_choice_slider_datetime | T7 |
| action_execution_event_vs_local_function_call | T8 |
| user_activation_gated_function_gesture_vs_programmatic | T1, T8 |
| agent_function_action_failure_reports_expression_error | T8 |
| tabs_switch_content, modal_open_shows_content | T8 |
| media_components_bind_url_and_name, divider_and_slider_datetime_render | T9 |
| validation_results_error_disables_warning_allows | T10 |
| accessibility_attributes_and_implicit_label_override | T0, T11 |
| multi_catalog_mixed_surface_rendering | T13 (or reasoned skip, no second catalog shipped) |
| v10_theme_dropped_in_permissive_mode_renders_like_none | T5 |
| fallback_states_unknown_type_and_cyclic_diagnostics | T2, T5 |
| teardown_unmount_releases_subscriptions | T4 |
| delete_surface_unmounts_view | T4 |
| type_change_under_same_id_resets_view_state | T5 |
| removed_components_release_subscriptions | T4 |

`accessibility.yaml`: 6 `accessibility_check` cases, T12.

## File Structure

```text
crates/a2ui-leptos/
  Cargo.toml  ARCHITECTURE.md  README.md
  src/lib.rs  error.rs  host.rs  table.rs  timers.rs  frame.rs  registry.rs  a11y.rs
  src/components/{text,layout,media,input,button,tabs,modal,fallback}.rs   (+ _tests.rs each)
  src/a11y_check.rs  structural.css
  tests/{adapter.rs,accessibility.rs,support/}
```

## Tasks

### T0. Runtime: accept `accessibility` and resolve it into `Node.accessibility`

Files: `crates/a2ui-runtime/src/{schema.rs,node/*,processor/*}`, tests side by side.

1. RED: a probe test that creates a surface whose Button has
   `accessibility: {label: {"@path": "/l"}, live: "polite"}` and asserts no `SchemaViolation`,
   then that `node.accessibility.label` follows `/l` through a `write`.
2. GREEN: treat `accessibility` as an envelope key beside `metadata` (open to the catalog schema's
   closed component), resolve `label`/`description` as `DynamicString`, `live` as an enum,
   `hidden` as `DynamicBoolean`; add `Node.accessibility: Accessibility` and include it in
   `NodeChange::Updated`.
3. RED/GREEN: invalid `live` value yields a typed error with the pointer.
4. Mutation check: remove the envelope-key allowance and see step 1 fail.
5. Commit: `feat(runtime): accept accessibility on components (t-2027)`.

### T1. Runtime: programmatic invoke gesture

1. RED: `invoke_with(surface, node, Gesture::programmatic())` on a user-activation-gated function
   call yields the documented refusal; `invoke` still passes with the user gesture.
2. GREEN: add `invoke_with`; `invoke` delegates with `Gesture::user()`.
3. Commit: `feat(runtime): invoke with an explicit gesture (t-2027)`.

### T2. Runtime: cyclic node state (only if Q11 is accepted)

1. RED: a surface whose `Card.child` points back to `root` yields `NodeState::Cyclic` on the
   revisited node and one `CYCLIC_REFERENCE` outbound error.
2. GREEN: implement in the node builder; amend decision 120 in the Plan 5 design note.
3. If Q11 is declined: add one reasoned skip for that case and drop this task.
4. Commit: `feat(runtime): cyclic node state and diagnostic (t-2027)`.

### T3. Scaffold the crate, dependencies and policy

1. Add `crates/a2ui-leptos` (`leptos =0.8.23`, feature `csr`; dev-dependency
   `wasm-bindgen-test 0.3.80`), license Apache-2.0, `rust-version = 1.88`.
2. Extend `deny.toml`: allow `BSL-1.0` and `CC0-1.0` (Q5), ignore RUSTSEC-2024-0436 (Q6), duplicate
   handling for `thiserror` and `getrandom`. Run full `cargo deny check` and `cargo audit` on
   the workspace; record the results in the commit body.
3. Wire `just wasm`, `just msrv`, `minimal-versions`, `scripts/fuzz_lock.py`, the CI jobs and
   `release-plz.toml` for the new crate; keep the `just deps` runtime rule.
4. Document the browser-test driver install (`chromedriver`) in AGENTS.md and CI.
5. RED/GREEN: one `wasm_bindgen_test` that mounts an empty div and passes.
6. Commit: `build(leptos): scaffold a2ui-leptos and its dependency policy (t-2027)`.

### T4. Host, `NodeTable`, timers, teardown

1. RED: `apply_changes` unit tests (native, no DOM): Created inserts, Updated sets, Destroyed
   removes and never resurrects an id.
2. GREEN: `NodeTable`, `Host` with `StoredValue<MessageProcessor>`, `handle`, `write`, `invoke`,
   batch application, `dispose_surface`.
3. RED/GREEN: timer test with `FixedClock`: one `set_timeout` follows `next_deadline_ms()`;
   dropping the handle cancels it.
4. Teardown cases: `teardown_unmount_releases_subscriptions`, `delete_surface_unmounts_view`,
   `removed_components_release_subscriptions` (active-subscription count is 0).
5. Commit: `feat(leptos): host, node table and timers (t-2027)`.

### T5. `NodeFrame`, keyed children, fallbacks

1. RED: browser tests for declared order, progressive arrival (placeholder upgraded in place),
   type change resets state, theme dropped, unknown type.
2. GREEN: `NodeFrame` returning `AnyView`, keyed `<For>` over child ids, `mount_to` with
   `UnmountHandle`, fallback element with `data-state`.
3. Commit: `feat(leptos): node frames, keyed children and fallbacks (t-2027)`.

### T6. Registry and structure components

Text, Row, Column, List (template repeaters: insert, delete, reorder, index), Card, Divider,
`RendererRegistry`, `structural.css`.

1. RED: per-component DOM tests; repeater reorder keeps element identity.
2. GREEN: renderers over resolved props; registry override test.
3. Commit: `feat(leptos): structure components and registry (t-2027)`.

### T7. Input components and two-way binding

TextField, CheckBox, ChoicePicker, Slider, DateTimeInput.

1. RED: dispatch an `input` event, assert a `write` happened and dependents updated; the input's
   own value comes from its signal.
2. GREEN: bindings through `Host::write`.
3. Commit: `feat(leptos): input components and two-way binding (t-2027)`.

### T8. Button, actions, Tabs, Modal

1. RED: click raises the outbound action with the resolved context; local function-call action;
   failed agent function reports an expression error; gated function refuses a programmatic call
   (needs T1); tabs switch content; modal open shows content.
2. GREEN: `Host::invoke`, `on_outbound` callback, Tabs, Modal (`dialog`).
3. Commit: `feat(leptos): button, actions, tabs and modal (t-2027)`.

### T9. Media and Icon

Image, Video, AudioPlayer, Icon bind URL and name; slider and datetime render cases.

1. RED/GREEN as T6. 2. Commit: `feat(leptos): media components and icon (t-2027)`.

### T10. Validation display

1. RED: an error check marks `aria-invalid` and disables the action control; a warning does not;
   messages are linked by `aria-describedby`.
2. GREEN: map `Node.validation`. 3. Commit: `feat(leptos): checks and validation display (t-2027)`.

### T11. Accessibility mapping and focus

1. RED: label, description, live, hidden attributes; implicit Button label from child Text;
   explicit label overrides; Tabs roving tabindex; Modal focus trap and return.
2. GREEN: `a11y.rs` maps `Node.accessibility` (needs T0) to attributes; focus handling.
3. Commit: `feat(leptos): accessibility attributes and focus (t-2027)`.

### T12. Rust accessibility checker and `accessibility.yaml`

1. RED: the six cases through `a11y_check` (accessible name, valid aria values, no
   hidden-but-focusable, label association).
2. GREEN: implement the checker; record each unimplemented axe rule as a reasoned skip.
3. Commit: `test(leptos): accessibility conformance with a Rust checker (t-2027)`.

### T13. Adapter conformance runner

1. Read `expectViewTree`, `expectErrors`, `expectOutbound`, `expectThemeAbsent`,
   `expectActiveSubscriptions` and the ops (`process_messages`, `unmount_surface`, and the rest
   the file uses) and run all 22 cases in the browser.
2. Remove the `[actions]` skip in `crates/a2ui-conformance/skips.toml` for passing cases; keep a
   specific reason for any other (multi-catalog if no second catalog ships).
3. Commit: `test(leptos): adapter conformance in the browser (t-2027)`.

### T14. Docs and release

`ARCHITECTURE.md` (under 50 lines), README section, AGENTS.md crate table, ADR-style note for
decisions 131 to 137, and a final dependency review. Commit:
`docs(leptos): architecture and usage (t-2027)`.

## Self-review

- Every Plan 5 output Plan 6 consumes is used: `with_nodes`, `Outcome.changes`, `take_changes`,
  `write`, `invoke`, `dispose_surface`, `expire`, `next_deadline_ms`, validation.
- No task re-implements resolution. T0 to T2 are the only runtime edits and each has a RED test.
- The risk list: Leptos 0.9 final may change APIs (Q1); `chromedriver` availability in CI;
  `Catalog` not `Clone` (Q12); the probe dependency numbers must be re-measured in T3.

## Amendments

(none yet; add per task during execution, as in Plan 5)

## Decisions

See the design document, decisions 131 to 137.
