# a2ui-rs Plan 5: node resolution, templates, checks, ChangeSet, linear scaling

**Parent task:** t-1689 (project `slider`). Sub-tasks T0-T13 are t-2071 to t-2084 (T0 t-2071 ... T13 t-2084).
**Design:** `docs/specs/2026-12-06-a2ui-rs-plan-5-design.md` (read it first; decisions 116-130 and
the owner decisions of 2026-12-06 are recorded there).
**Rules:** ADR-015 (breaking changes allowed; no shims, fallbacks, or half-features), AGENTS.md.
TDD per task: failing test, minimal code, `just check`, commit `type(scope): ... (t-20NN) (t-1689)`.

## Global Constraints

No serde, I/O, async or randomness in the runtime; injected `Clock`; wasm32-ready. `Error` stays
within 128 bytes (every task adding a `ProcessFailure` variant extends the size test). Files under
500 lines. `ARCHITECTURE.md` at most 50 lines (Task 0 compacts both before anything is added).
Sibling `_tests.rs`, speculoos and rstest, names `unit_scenario_result`. Vendor files change only
via `vendor/sync.sh`. New public types: `Clone + PartialEq + Debug`, `#[non_exhaustive]` where the
design says; re-export in `lib.rs` and its crate doc.

## Review Focus

1. Task 2: the incremental `Graph` returns the same first offender as the whole-surface checks.
2. Task 5: the evaluator's `reads`/`calls` are complete, or reactivity silently misses updates.
3. Task 7: a refused message leaves tree, watchers and queue untouched (pure delta).
4. Task 8: instance ids and identity, including `children: [a, a]`.
5. Tasks 7 and 9: `created_emissions` and `emissions` count `Updated` entries per message correctly.
6. Task 13: no `// MVP: t-1689` marker and no `t-1689` skip reason remains.

## Remaining `resolve_nodes` cases

| Case | Task |
| --- | --- |
| unknown_component_type_placeholder, pending_child_replacement | T6 (UnknownType, Pending), T7 (arrival) |
| component_type_change_replaces_node, explicit_child_list_reorder_preserves_identity, complete_property_update | T7 |
| nested_array_child_references_tabs | T6 |
| inline_create_applies_data_before_components, separate_data_message_keeps_arrival_order | T7 |
| scoped_binding_write | T9 |
| metadata_cleared_when_update_omits_it, metadata_and_props_update_together | T11 |
| invoke_action_with_dispatch_metadata, dispatch_time_event_context | T11 |

## Amendments from the second docs review

See the design's "Review amendments": Task 2 owns the `Surface` storage rewrite and tests removal through
`Graph::remove`; the `outcome.rs:10` and `composition.rs:27` markers go in Task 7; `dispose` is
`dispose_surface`; Task 7 tests that a refused message sends no call.

## Amendments from Task 1 (t-2072)

- The red baseline measured by `just perf` is all three cases, not composition alone: relaxed 15.1x,
  none 16.0x, composition 16.6x at 4n (limit 8). Today's whole-surface checks are quadratic under
  every rule set, so Task 2 turns all three green, not only composition.
- `validation_config: none` maps to `ValidationRules::permissive()` (a root listing absent items
  cannot pass strict rules; cycle and depth limits stay on in every processor) and `relaxed` to
  strict rules allowing orphans, dangling references and a missing root.
- The normal-run skip lives in `handlers::growth::skip_reason` (called by `tests/core.rs`), not in
  `skips.toml`; `just perf` runs `A2UI_RUN_TIMING=1 cargo test --release ... message_processor_scaling`.
  `ACTIONS_UNTIL` in `skips_tests.rs` drops `measure_growth`.

## Decisions

116-130 as in the design. Plan-level: scaling tasks (0-3) merge first and are independently
shippable (owner decision 7).

## Conformance inventory

31 `resolve_nodes` cases (24 on a v0.9.1 catalog, replayed through the upgrade: owner decision 1;
7 native v1), 3 `measure_growth`, 26 `[cases]` skips marked t-1689, 2 `[actions]` entries.

| Case(s) | Turned on by |
| --- | --- |
| measure_growth: relaxed, none, composition | T1 (handler), T2 (composition, scaling) |
| nested defaults: `validate_args_does_not_apply_nested_default` inverted | T3 |
| root_lifecycle, shared_definition_independent_instances (use `remove_component`) | T7 |
| delete_surface_disposes_tree (shared_child), dispose cases | T7 |
| out_of_order (needs `set_data`), same_nodes, replaced_nodes, destroyed | T7 |
| template_membership, index, `@index` x4, multi-catalog | T8 |
| data reactivity, 6 `dynamic_boolean_*` cases, writes, formatString x6, format_currency, format_date, logical, pluralize, catalog-id override | T9 |
| the other 2 `dynamic_boolean_*` cases, `reactive_check_props_on_node` (empty), `validation_result` x6 | T10 |
| function_action_without_event, metadata_only_update, `event_property_is_not_an_action` (catalog `event_property_catalog_v1_0.json`) | T11 |
| calls settled, `uiBindingScenario` x3, schema-only routing case | T12 |
| `cyclic_component_reference_same_scope` | stays skipped (owner decision 2) |

Each task lists the exact case names it removes from `skips.toml`; Task 13 audits the table.

## File Structure

New: `node/` (tree, node, prop, id, resolve, refresh, watch, validation), `surface/graph.rs`,
`catalog/{walk,props}.rs`, `processor/{changes,nodes}.rs`, conformance `handlers/{growth,nodes}/`,
`nodes_upgrade.toml`, `fuzz_nodes`. Edited: `catalog/validate_args.rs`, surface, processor,
evaluator, subscribe, outcome, both `ARCHITECTURE.md`, `skips.toml`, `skips_tests.rs`, `lib.rs`, the
leptos design lines 93/103/112.

## Tasks

### Task 0 (t-2071): ARCHITECTURE compaction and skip-table guards

1. Failing test first: `skips_tests.rs` `explained` list accepts the new mark "Plan 5 task"; the
   `actions_table_has_only_the_plan_5_and_6_entries` test is rewritten to name the expected entries
   per task, so each later task shrinks it deliberately.
2. Compact `a2ui-runtime/ARCHITECTURE.md` and the conformance one (each 50 lines now, blanks included) to free
   at least 12 lines each, without dropping a contract.
3. Edit the `[actions]` reasons in `skips.toml` to name Task 1 and Task 7. `just check`. Commit `docs(runtime): make room in ARCHITECTURE for Plan 5 (t-2071) (t-1689)`.

### Task 1 (t-2072): the `measure_growth` handler

1. Tests: handler runs sizes n/4n with warmup, 5 alternating runs, medians, ratio against `max_ratio`.
2. Implement `handlers/growth/`. Normal runs record the 3 cases `skipped` with "timing: run by
   `just perf`"; `just perf` with `A2UI_RUN_TIMING=1` runs and records them `passed`.
3. Add the `just perf` recipe; remove `measure_growth` from `[actions]`.
4. Composition is expected to fail the ratio until Task 2; record it as the red baseline. Commit.

### Task 2 (t-2073): `Graph`, `remove`, and incremental topology

1. Tests first: seeded random differential test against the old whole-surface checks kept under
   `cfg(test)` (same variant, ids, path, cycle ids, every rule combination); "append child n times to
   one parent" scaling test (ratio at most 6, plan-chosen); removal under strict and relaxed rules;
   `parents` keyed by absent ids.
2. Implement `surface/graph/` (with the `Surface` storage rewrite): positions (`BTreeMap` seq plus id map), parents, depth, ordered
   unreachable; seed from the edge-set diff; `GraphDelta` built without mutation; `Surface::view`
   replaces `merged`; composition re-run on removal and on newly reached edges.
3. Extend the fuzz target with the invariant assertions. `just check`.
4. `measure_growth` composition goes green. The MVP markers stay until Task 7. Commit.

### Task 3 (t-2074): nested schema defaults

1. Invert `validate_args_does_not_apply_nested_default`; add rstest cases for `properties`, `items`,
   `prefixItems`, `allOf`, `$ref`, and "no invented parent".
2. Implement in `catalog/validate_args.rs`. Remove the skips marked "nested defaults". Commit.

### Task 4 (t-2075): typed `PropKind` from one catalog walker

1. Tests: `props_of(catalog, "Text")` yields `Binding(DynamicString)`, `Child`, `Children`, `Action`,
   `Checks`, `Plain`; nested positions via `SlotStep`; the event-name property is `Plain`.
2. Extract `catalog/walk.rs` (visitor) from `slots.rs`; add `catalog/props.rs`. Both under 500 lines;
   existing slot tests unchanged. Commit.

### Task 5 (t-2076): evaluator reads, calls, scoped evaluation; `Watchers` unwatch

1. Tests: `Evaluation.reads` and `.calls` for path, `formatString`, call args, `@index`; `Watchers`
   `unwatch` and the prefix index (a write finds only matching watchers).
2. Implement; add `evaluate_scoped`; `evaluate_reactive` becomes its root case. Commit.

### Task 6 (t-2077): node model and `with_nodes`

1. Audit first: list the green `validate` cases that expect raw bindings or call the agent. Zero raw
   expectations: resolved becomes the only snapshot mode. Otherwise STOP and report to the owner.
2. Tests, then `node/` types (`Node`, `NodeId`, `NodeState`, `Prop`, `Validation`, `CheckResult`),
   `MessageProcessor::with_nodes`, `root`, `node`, tree creation at `createSurface`, dropped in
   `delete_surface`. `StateLimits::max_nodes`, `NodeLimit` and the size test. Commit.

### Task 7 (t-2078): ChangeSet, lifecycle, `remove_component`, core harness ops

1. Tests: pure-delta refresh (a refused message changes nothing); `Created` then `Updated`;
   `take_changes` after an `Err`; each id destroyed once; root removal gives no node.
2. Implement `processor/changes.rs`, `refresh`/`commit`, `dispose_surface`, `remove_component`, removal of the two MVP markers (`outcome.rs:10`, `composition.rs:27`),
   `Outcome.changes`. Harness: `set_data`, `same_nodes`, `replaced_nodes`, `destroyed`, `data`, the
   v0.9.1 upgrader and `nodes_upgrade.toml`. Remove `resolve_nodes` from `[actions]` once its handler
   runs; the remaining cases stay skipped with a "Plan 5 task N" reason until their task. Commit.

### Task 8 (t-2079): templates

1. Pin the nested instance-id rule from fixtures before code (design section 6).
2. Tests: expansion, scope, `@index`, append/insert/remove tail, non-array, `children: [a, a]`.
3. Implement; template index kept per node. Remove the `@index` x4 and multi-catalog skips. Commit.

### Task 9 (t-2080): data reactivity and writes

1. Tests: a write under a read path refreshes watchers, an unrelated write does not; `write` applies
   `Binding.write`; the 6 `dynamic_boolean_*` cases; the formatString, format_currency, format_date,
   logical, pluralize and catalog-id-override cases.
2. Implement `write`, watch registration, coercion by `DynType`. Commit.

### Task 10 (t-2081): checks

1. Pin `validationResult` presence and `severity` from `validation_result.yaml` before code.
2. Tests, then `node/validation.rs`; the remaining 2 `dynamic_boolean_*` cases,
   `reactive_check_props_on_node`, the 6 `validation_result` cases. Commit.

### Task 11 (t-2082): actions and metadata

1. Tests: `Prop::Action(Value)` equality drives emission; `invoke` builds the `ActionScope` from the
   node and calls `dispatch_action`; metadata mirrors the envelope and clears when omitted.
2. Implement `invoke`; remove the related skips. Commit.

### Task 12 (t-2083): settled calls and `uiBindingScenario`

1. Tests: a `Settled` call refreshes nodes holding its key with `Pass::Again`; the 3
   `uiBindingScenario` cases; the schema-only routing case.
2. Implement the invalidation hook; verify `handlers/routing` still reaches `evaluate_reactive`
   (owner decision 6). Commit.

### Task 13 (t-2084): harness completion, `fuzz_nodes`, docs

1. Add the `fuzz_nodes` target; audit `skips.toml` (no `t-1689` reason, no `// MVP: t-1689` marker,
   `[actions]` without these two entries); update `skips_tests.rs`.
2. Update both `ARCHITECTURE.md`, the crate doc, and the leptos design lines 93/103/112.
3. `just check`, `just perf`. Commit.

## Self-review

- Every `resolve_nodes` and `measure_growth` case and the 26 skips map to a task above or to a stated
  stay-skipped reason (owner decision 2, `[versions]`, Decision 72).
- Tasks 0-3 are mergeable alone. Task 6 stops on its audit rather than adding a dual mode.
- Scaling thresholds are plan-chosen margins, not upstream's.
