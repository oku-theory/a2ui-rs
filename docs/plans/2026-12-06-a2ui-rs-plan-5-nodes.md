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
| component_type_change_replaces_node, explicit_child_list_reorder_preserves_identity | T7 |
| complete_property_update | T8 |
| nested_array_child_references_tabs | T6 |
| inline_create_applies_data_before_components, separate_data_message_keeps_arrival_order | T7 |
| scoped_binding_write | T9 |
| metadata_cleared_when_update_omits_it, metadata_and_props_update_together | T11 (done, slice 1) |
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

## Amendments from Task 2 (t-2073)

- The closure of the seeds is processed whole (Kahn within it), with no "stop where the depth is
  unchanged" pruning: pruning needs the old depths of every child, and the closure is already
  proportional to what the message can change.
- Removal has no `Graph::remove`: a message lists the ids it removes in `Staged.removed` and
  `Graph::stage` handles them with the edge diff, so one path serves both. Nothing in the protocol
  removes a component until Task 7's `remove_component`; Task 2 tests removal through `Staged.removed`.
- The fuzz invariant assertions have no target to live in: no fuzz target drives `MessageProcessor`
  (`message_parse` only parses). The seeded differential test (`surface/graph/mod_tests.rs`, six fault
  kinds asserted met) holds the incremental graph to the whole-surface oracle: it compares the first
  fault and, after every message accepted or refused, the whole stored graph with one rebuilt from
  scratch (`oracle::rebuild`). A processor target, and its invariant assertions, belong with Task 7's
  `remove_component` (owner: Task 7), when a message sequence can also remove.
- The scaling test counts steps (`WORK`), not wall time: the large run may take at most 6x the small
  run's steps at 4x the size. It sends the container once, then one leaf per message (the design's G8
  shape, not the plan's "append a child n times to one parent"), under relaxed and permissive rules,
  plus a strict case (a binary tree, each message adding a leaf and resending its parent). Composition
  work is not ticked; the `measure_growth` composition case carries that claim. `just perf` (release)
  passes all three cases (relaxed, none, composition) at the limit of 8, where Task 1 measured 15.1x,
  16.0x and 16.6x.
- `STEPS_PER_EDGE` is 6 (it was `2 * count` of `EDGE_VISITS`): `WORK` counts nodes, edges and entries
  in several passes, and the densest linear-walk case (the diamond lattice) measures just under 6.
- `Graph` keeps no too-deep set: depth is checked on every commit, so a stored surface is never too
  deep and `too_deep` reads only the delta. The design's "too-deep offenders" line is amended.
- Known limit: a child shared by P parents costs O(P) per message that edits one of its parents (its
  parent map is copied into the delta, and relaxation re-reads every parent of a seed to take the
  deepest), so P such messages cost O(P^2). The copy is counted in `WORK`. Not claimed linear (G8 is
  claimed for the container-then-children shape only).
- Composition re-runs on the edges of the components a message sends and on newly reached ones, not on
  removal: removing a component adds no edge, and a removed id sent again is a sent component. Task 7
  adds the processor-level removal tests (`Staged.removed` is empty in every production path until
  then).
- `View` holds the removed ids as a set of stored ids, so lookups are O(1) and `len` cannot underflow.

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
| data reactivity, writes, formatString x6, format_currency, format_date, logical, pluralize, catalog-id override | T9 |
| `reactive_check_props_on_node` (empty), `validation_result` x6 | T10 |
| function_action_without_event, metadata_only_update | T11 (metadata done, slice 1) |
| the 8 `dynamic_boolean_*` cases (derived copies), `event_property_is_not_an_action` (catalog `event_property_catalog_v1_0.json`) | T7: they pass on the tree Task 6 built (coercion in `node/resolve.rs`) |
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
   `Binding.write`; the formatString, format_currency, format_date,
   logical, pluralize and catalog-id-override cases.
2. Implement `write`, watch registration, coercion by `DynType`. Commit.

### Task 10 (t-2081): checks

1. Pin `validationResult` presence and `severity` from `validation_result.yaml` before code.
2. Tests, then `node/validation.rs`;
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

## Amendments from Task 3 (t-2074)

- Defaults fill through a new `catalog/defaults.rs` walker, not inside `validate_args.rs`: it follows
  `$ref` (through the pruned function document) and `allOf` to a schema's parts, and descends
  `properties`, `items` and `prefixItems`. `ArgsSchema` keeps the `args` schema instead of a
  top-level defaults list; `missing_argument` asks the same walker, so a required property whose
  default sits behind a `$ref` counts as defaulted.
- No hop bound on `$ref` chains: the catalog load refuses a `$ref` cycle, so the walk ends.
- The skip owned by "nested defaults" was one entry,
  `test_agent_routing_schema_only_function_sends_parsed_arguments` (Task 12's schema-only routing
  item therefore needs nothing more from Task 3).

## Amendments from Task 4 (t-2075)

- The walker is generic over a `Visitor` (`catalog/walk.rs`): `leaf(common type name)`, `place`
  (re-roots a leaf, e.g. one id under `items` becomes a list at the array) and `REFUSES`. Slots refuse
  positions under unsupported keywords and in recursive definitions (`Some("child slot")`); props
  drop them to `Plain` (`None`). `$ref` cycles are refused at compile, so a recursive position
  never reaches props.
- `Checks` is the `Checkable` mixin: a component's `checks` list lives inside that common type, so
  the walker maps a `$ref` to `Checkable` to `Checks` at `[Key("checks")]` rather than walking
  `CheckRule`.
- `ComponentDef::props()` lists the classified positions in walk order, then a `Plain` entry per
  remaining top-level property (not `id`, `component`) by name. Positions inside an `Action`,
  `Dynamic*` or `Checkable` are never listed. `DynType`/`PropKind`/`PropSpec` are `pub(crate)`;
  `props()` carries a `cfg_attr(not(test), expect(dead_code))` that Task 6 removes when it reads it.
- Review fixes: the `checks` step is appended once in `props::attach`, after every re-rooting (the
  walker re-places a leaf at each `$ref` hop, so a `place` that pushed it was not idempotent). A
  property with any classified position is listed only through those positions, and a `oneOf` of
  several kinds lists one prop per kind in walk order; Task 6 must filter `Checks` out of
  `Node.props`. A `Button`-shaped synthetic test and one over the shipped basic catalog
  pin the real shapes.

## Amendments from Task 5 (t-2076)

- `Evaluation.reads` is `pub` (sorted, once each, a path with no value counts); `Evaluation.calls` and
  `Resolved.calls` are `pub(crate)`: `CallKey` is crate-private and nothing outside the crate needs it.
  `Resolved.calls` carries `cfg_attr(not(test), expect(dead_code))` that Task 6 removes when nodes read it.
- `reads` records the resolved absolute pointer of every path binding, template part and call argument
  (they share one `Seen` set across the frame, so `formatString` interpolations are included), and the
  scope base for `@index`. `calls` records every request the router was asked for, however it answered
  (sent, joined, cached or failed), so a node holding a key refreshes on its settlement.
- `Watchers<K>` needs `K: Clone + Ord`; `Pointer` derives `Ord`. Storage is a pointer-ordered map
  (ancestors by lookup, descendants by one range) plus a per-key list for `unwatch`; `notified` keeps
  registration order. The prefix-index claim is tested on `candidates` (cfg(test)).
- `evaluate_scoped(surface, value, ScopeSpec, Pass)` and `ScopeSpec { base, index }` are `pub(crate)`;
  `evaluate_reactive` is `evaluate_scoped(.., ScopeSpec::root(), ..)`. Task 5 owns no skips or markers.

## Amendments from Task 6 (t-2077)

- The node limit reuses `Error` `StateLimit { what: "Node" }` (message "Node limit of N exceeded"); no new `NodeLimit` variant. Counting is per occurrence, so a diamond counts each visit. The limit is ignored while nodes are off.
- A new `ProcessFailure::UnknownComponentType` (`ErrorCode::UnknownComponentType`, wire `UNKNOWN_COMPONENT_TYPE`, category catalog, carries the surface id) is raised once per unknown-typed component (not per occurrence) when the tree is built; upstream's `node_resolution.yaml` demands it, so the wire emission is by design; the node is a placeholder (`NodeState::UnknownType`). Upstream's `unknown_component_type_placeholder` needs it.
- Only `DynamicBoolean` props are coerced (`"True"` true, other strings, `{valid:false}` and null false); other kinds keep the evaluated value. A binding whose agent call is still pending is `null` whatever its kind, boolean included, until the answer comes. `Checks` specs are filtered out of node props.
- A node carries only the props its catalog declares; a `children` list with a non-string item is refused by the schema before a build. There is no separate size test: the limit tests count nodes per occurrence.
- Template children are empty, and `validation` and `metadata` are `None`, until Tasks 8, 10 and 11 fill them (metadata: filled by slice 1).
- The tree is created only at `createSurface`, before the surface is stored; `evaluate_scoped` was split so an `Evaluating` struct evaluates against a surface not yet inserted. A failed build calls `PendingCalls::forget_surface` and drops the outbound calls.
- `NodeTree` registers each node's reads and calls as watches (`Watchers<NodeId>` and a `CallKey` index); Tasks 7 and 9 consume them.
- Conformance `validate` now builds a node-building processor and reads the resolved snapshot (`handlers/snapshot.rs`): nodes by instance id, `Node`/`Nodes` props as instance ids. A component no node holds (orphan, missing root) falls back to the raw component; a pending node has no entry. `isValid`, `validationErrors`, `validationResults` and `validationResult` are surface keys by component id, valid and empty for a node without checks. No green `validate` case expected raw bindings, so there is no second mode. Because nothing refreshes the tree until Task 7, the harness refuses a resolved `components` or validation expectation on a surface updated since its `createSurface`. `resolve_nodes` stays in `skips.toml` `[actions]`.

## Amendments from Task 7, slice 1 (t-2078)

Task 7 is cut in slices; slice 1 is the change queue, with no refresh yet.

- Done: `processor/changes.rs` (`ChangeSet: Default + Clone + PartialEq`, `merge` appends in order;
  `NodeChange::{Created, Destroyed}`), `Outcome.changes` (merged by `Outcome::merge`; the `outcome.rs`
  MVP marker is gone), the processor queue, `take_changes`, `dispose_surface`, `created_surfaces`,
  `deleted_surfaces` and `paths` (one per `updateDataModel`). A `createSurface` queues `Created` for each
  node of its tree, `deleteSurface` and `dispose_surface` queue `Destroyed` for each node once.
- `handle`, `handle_with`, `handle_with_activation` and `handle_batch*` drain the queue into the outcome
  on `Ok`; `handle_batch*` applies its messages without draining, so an `Err` leaves every applied
  message's changes queued (tested). The other `Outcome`-returning calls (settle, expire, actions) queue
  nothing yet and do not drain; Task 12 adds the settle refresh.
- `NodeChange::Updated` is not added yet: nothing produces it until the refresh slice, which adds the
  variant (the enum is `non_exhaustive`) with its first producer. The coalescing rule (one `Updated` per
  node per message, `Created` then `Updated` kept) is built into the delta of that slice, not into
  `ChangeSet`, which only appends.
- `dispose_surface` returns the whole queue, so its outcome also delivers what an earlier failed batch
  left queued (the refresh slice must not assume only this surface's `Destroyed` entries). It cancels no
  pending calls and forgets no call state (caller's job, or a later slice); `dispose()` of the whole
  processor stays call-only and destroys no tree. `paths` reports `updateDataModel` only: action writes
  (`actions.rs`) are not reported (their node refresh: slice 4). `NodeTree::ids` is in ascending id order (allocation
  order); `Created`/`Destroyed` lists follow it.
- Remaining for Task 7: the refresh delta (`NodeTree` parent tracking, `by_component` index, matching by
  (component id, data path, occurrence), `set_undoable` candidate, record-only router mode in
  `rpc/pending.rs`), `remove_component` with its `ProcessFailure` variant and size test, the
  `composition.rs` marker, and the conformance `resolve_nodes` handler with its ops, the v0.9.1 upgrader,
  `nodes_upgrade.toml` and the skips.

## Amendments from Task 7, slice 2 (t-2078)

Slice 2 is the refresh delta; `build` is gone, a fresh build is a refresh against an empty `NodeTree`.

- `node/refresh.rs` computes a pure `Delta` (`node/delta.rs`: held nodes with their reads, created,
  destroyed, `Updated` per node, outcome) against candidate definitions or data; `NodeTree::commit`
  applies it. A refusal (node limit, errors) leaves tree, watchers, queue and calls untouched; the
  `NodeId`s it allocated are burned. The limit is checked exactly at the end (`len - destroyed + created`).
- Identity: a node keeps its id while component id, type, data path and occurrence among siblings hold.
  A pending placeholder whose definition arrives, or a type change, destroys the node with its subtree,
  creates a fresh one and marks the parent `Updated` once. Dirty nodes are processed in ascending id order.
- `NodeChange::Updated {surface, node, props, metadata, validation}` added; `ChangeSet::created` removed.
  A node is `Updated` only when something differs; `Created` then `Updated` is kept across a batch.
- `rpc/pending.rs` has a `Recorder` router: it mutates nothing, records wanted calls, counts
  `in_flight + wanted` against the limit and treats a cached failure as a miss. `PendingCalls::send`
  replays the wanted calls at commit only.
- `update_data_model` finds readers with `NodeTree::notified(write)`; on a refused refresh the write is
  undone (`set_undoable` now returns `(Undo, Write)`). A deletion has no undo and cannot fail until
  templates exist (Task 8), so the undo-on-error path is untested until then.
- Limitation: refresh uses First semantics, so a failed call is re-sent when its node is refreshed;
  `Pass::Again` for settle comes in Task 12. Action writes (`actions.rs`) refresh their nodes since slice 4.
- `Updated.metadata` and `.validation` are always false until nodes carry them (Tasks 10, 11; metadata superseded by slice 1), and no
  test pins them. The `Recorder` treats every call as reactive and ignores `Mode`. The refresh-time
  retry of a cached failure (First semantics) is tracked with Task 12 (t-2078 follow-up).
  `NodeTree::commit` debug-asserts that a held node is not destroyed and that a child's id exceeds its
  parent's; Task 8's template matching must keep both.
- Remaining for Task 7: `remove_component` with its `ProcessFailure` variant and size test, the
  `composition.rs` marker, and the `resolve_nodes` harness ops (`set_data`, `same_nodes`,
  `replaced_nodes`, `destroyed`, `data`, `update_components`), the v0.9.1 upgrader, `nodes_upgrade.toml`
  and the `skips.toml` `[actions]` removal.

## Amendments from Task 7, slice 3 (t-2078)

Slice 3 is `remove_component` (`processor/remove.rs`).

- It stages `Staged { removed: [id] }` through the same `topology::stage`, `composition::check` and
  `prepare_nodes` path as `update_components`, under the processor's own rules (no per-call rules
  argument, unlike `handle_with`), and drains the queue into `Outcome.changes` like `handle`.
- New `ProcessFailure::ComponentNotFound { id }` (`Integrity`, `IntegrityError`, "Component '<id>' not
  found on the surface"); the error carries the surface id. An unknown surface is `SurfaceNotFound`.
  The size test is the existing `< 128` bound.
- A relaxed removal of a listed child leaves a `Pending` placeholder (the old node `Destroyed`, a new
  one `Created`, the parent `Updated` on `children`); removing `root` destroys the whole tree and
  leaves no root node. A refused removal changes neither surface, tree nor queue (mutation-checked on
  the strict dangling test).
- The `composition.rs` MVP marker is gone. A removal calls the composition check as `update_components`
  does, but sends no component and adds no edge, so the call refuses nothing today (no test can reach a
  refusal; it is a parity hook). The `outcome.rs` marker was already gone before this slice (grep finds
  no MVP or `t-1689` marker in the crate sources), so the Task 13 audit has none left to remove.
- A removal never raises the node count (a placeholder replaces the subtree), so `max_nodes` cannot
  refuse it and has no removal test; strict rules refuse a dangling edge or a root removal that leaves
  other components, both tested.
- Remaining for Task 7: the `resolve_nodes` harness ops (`set_data`, `same_nodes`, `replaced_nodes`,
  `destroyed`, `data`, `update_components`, `remove_component`), the v0.9.1 upgrader, `nodes_upgrade.toml`
  and the `skips.toml` `[actions]` removal.

## Amendments from Task 7, slice 4 (t-2078)

Slice 4 is the conformance `resolve_nodes` handler (`handlers/nodes/`), the v0.9.1 upgrader and
`nodes_upgrade.toml`. It finishes Task 7.

- Ops run: `set_data`, `update_components`, `remove_component`, `process_messages`, `dispose`. `write`
  and `invoke` are not run (Tasks 9 and 11): a case using one is skipped by name in `skips.toml`
  `[cases]` with its task. Assertions run: `nodes` (every mounted address, named fields only, plus
  `metadata`), `emissions`, `created_emissions`, `metadata_emissions`, `same_nodes`, `replaced_nodes`,
  `destroyed`, `data`, `errors`. `events` and `functions` are refused as unknown keys until Task 11 (superseded by Task 11 slice 3: they run).
- Upstream's md says `emissions` is required on every step, but its `dynamic_boolean_*` steps omit it.
  The harness reads an absent `emissions` as `{}`, like `metadata_emissions`.
- The initial `expect` of a case is `{nodes: ...}`, read as `expect.nodes`.
- The harness runs under relaxed rules (orphans, dangling references, missing root, unknown elements)
  because the cases stream components out of order and add an unregistered type.
- Version classification: a `resolve_nodes` case takes the version of its fixture's catalog. A path
  under `specification/vN_M[_P]/` names it (the v0.9.1 catalog is not vendored), else the catalog's
  `protocolVersion`. The upstream v0.9.1 cases stay skipped by `[versions]`.
- `nodes_upgrade.toml` lists 23 derived copies (every v0.9.1 case but
  `cyclic_component_reference_same_scope`, skipped by name for Decision 72). Each copy runs as
  `<case>::upgraded`, skipped by name in `[cases]` until its `task`, and is not recorded in the
  manifest. A trial `nodes_upgrade_toml_matches_the_suite` fails when the list, the suite and the skips
  disagree.
- Run now, not skipped: the 8 `dynamic_boolean_coercion_*` derived copies (`task = 7` in
  `nodes_upgrade.toml`), the native v1.0 `event_property_is_not_an_action` and the two `inline_create` cases.
- Skipped by name until their task: templates (`template_membership`, `complete_property_update`: T8;
  `scoped_binding_write`: T9), `write`/`invoke` and the v1.0 function-call action (T11), node metadata
  (`metadata_*`: T11), node validation (`reactive_check_props_on_node`: T10). `function_action_without_event` is a derived copy of a v0.9.1
  case; its v1.0 function-call action is not upgraded by the mechanical rewrite, so it stays skipped (T11; superseded by Task 11 slice 3: the rename is done and it runs).
- `nodes_upgrade.toml`'s `task` and `skips.toml` are tied: a copy marked later than 7 must be skipped
  by name for that task, one marked 7 must not be. The rewrite refuses a `createSurface` message and
  would take a literal `{path: x}` object for a binding (no case has one).
- A node made and destroyed by one step has no observed address and is not counted in `destroyed`.
  `fixture` sets a case's version only for `resolve_nodes`.
- Not run yet: the runner-level checks of `node_resolution.md` that the last emitted props equal the
  final props, that earlier binding values stay snapshots, and that the initial expectation ran no
  action or function.
- `resolve_nodes` left `[actions]`. The stale-tree guard of `processing.rs` is gone: `validate` reads
  the refreshed tree.

## Amendments from Task 8 (t-2079)

- Nested instance ids: no fixture pins them, so the design's rule stands: `{id}_{i1}_{i2}`, the
  outer index first (`cell_1_0`). `Node.items` (`pub(crate)`) holds the positions, outermost first;
  the last one is what `@index` reads.
- A template node watches the whole array path, not its length and keys: `Watchers` cannot express
  those. Correct, though it re-matches on any write below the array.
- Children are matched by (component id, item path, occurrence), which gives append (new node),
  insert (shifted nodes re-emitted) and tail removal (leftover nodes destroyed) with no extra index.
- A `DynamicString` binding is coerced to text (`@index` is a number; the fixtures expect `"1"`).
- `@index` outside a template, met by a node build, refuses the message as a `ValidationError`
  (`ProcessFailure::IndexOutsideTemplate`, undone like the node limit), not a reported
  `ExpressionError`: the fixture `test_index_function_outside_loop_error` demands it.
- Harness (setup, not a runtime workaround): `process_messages` and `validate` bind the basic
  functions to every loaded catalog, and the id `basic` aliases the basic catalog, not the first
  declared one (`test_multi_catalog_format_string_index_and_catalog_call_without_default`).
- Skips removed: `complete_property_update`, `template_membership` (their `nodes_upgrade.toml`
  copies are now `task = 7`), the four `@index` cases, the multi-catalog case. `scoped_binding_write`
  stays (T9), its reason reworded. The temporary `template_children_hold_no_node_yet` test is gone.
- Overlap with Task 9: the `DynType::String` coercion lands here because the `@index` fixtures need
  it; it is global (null and a missing path become `""`, an object compact JSON), pinned by
  `a_string_binding_is_coerced_to_text`. Task 9 owns the remaining coercions.
- `nodes_upgrade.toml`: the `complete_property_update` and `template_membership` copies moved from
  `task = 8` to `task = 7`.

## Amendments from Task 9 (t-2080)

- `MessageProcessor::write(surface, node, property, value)` lives in the new `processor/write.rs`,
  with `apply_write` (shared by `updateDataModel` and node writes) and `write_data`, moved out of
  `processor/mod.rs`. A node write refreshes the watchers of the written path, and is undone with
  the data model when the refresh refuses it. `ChangeSet.paths` records node writes too.
- New `ProcessFailure` variants: `NodeNotFound` (unknown node id), `NotWritable` (the property is
  not a `Prop::Binding` with a `write` pointer) and `TemplateSyntax` (a `${...}` expression that does
  not parse, or nests too deep). `TemplateSyntax` refuses the message as a `ValidationError`, like
  `@index` outside a template, on build and on refresh (the write is undone). The upstream cases
  `syntax_error_unclosed_brace` and `max_depth_exceeded_error` demand it.
- `DynamicString` coercion narrowed: the boolean a function call returns stays boolean (`and`, `or`,
  `not` return one and `test_function_logical_and_or_not` expects it); every other value, a bare
  path to a boolean included, still becomes text. This refines the Task 8 note, pinned by
  `a_string_binding_is_coerced_to_text` and `a_boolean_a_call_returns_stays_a_boolean_in_a_string_binding`.
- A refused refresh undoes the write; a deletion has no `Undo`, so the removed value is set again
  (`restore`). A function that parses data text as a template makes a data write refusable; a
  template over the expression limits stays an ordinary evaluation error.
- `write` stores the value verbatim: no `DynType` coercion or schema check. Watch registration and
  coercion by `DynType` for reads were done in Task 7.
- Harness: the `nodes` handler gains a `write` op (`node`, `property`, `value`). A function call
  naming a `catalogId` now has that catalog aliased (`test_multi_catalog_function_call_catalog_id_override`).
- Skips removed: `scoped_binding_write` and the 11 `t-1689 (node resolution)` cases
  (`data_type_coercion_matrix`, `escaped_interpolation_sequence`, `max_depth_exceeded_error`,
  `nested_function_call`, `string_interpolation_multiple_bindings`, `syntax_error_unclosed_brace`,
  `format_currency_locale_and_symbol`, `format_date_tr35_tokens`, `logical_and_or_not`,
  `pluralize_categories`, `multi_catalog_function_call_catalog_id_override`). The
  `nodes_upgrade.toml` copy of `scoped_binding_write` moved to `task = 7`.
- Not done here: action writes (`actions.rs`) skipped the node refresh (done in slice 4), and the
  `DynamicNumber` / `DynamicStringList` coercions have no fixture yet (accepted: no task owns a
  fixture for them). `catalogId` aliasing scans component calls only (Task 11 `invoke` steps need
  it too).
- Correction: the eight `dynamic_boolean_*` cases already pass (Task 7 resolves them, no skip names
  them; `nodes_upgrade.toml` keeps `task = 7`), so neither Task 9 nor Task 10 owns any of them.
  Task 10 owns only the `isValid`-dependent cases (`reactive_check_props_on_node`, the
  `validation_result` cases).
- Task 9 is complete for the cases that exist; the deferrals above (action-write node refresh to
  Task 11, the two coercions without fixture, `invoke` catalogId aliasing) are accepted.

## Amendments from Task 10 (t-2081)

- Checks live in `Builder::checks` (`node/resolve.rs`, called by `fill` for a component whose catalog
  def lists a `Checks` prop) and `CheckResult::read` / `Validation::of` (`node/validation.rs`), not a
  separate `node/checks.rs`. A node whose `checks` list is absent or empty holds `validation: None`
  (the `validate` snapshot reads it as valid and empty). Each condition evaluates in the node's scope
  and its reads and calls join the node's watches, so a write refreshes the validation and
  `NodeChange::Updated.validation` is set (`Updated::between` already compared it).
- Pinned from `validation_result.yaml`: `validationResults` holds failed results only, each `{valid,
  code?, message?, severity}` with absent keys omitted; `validationResult` is the first failed one
  (`null` when none fail), and the harness compares it by the fields the case names, because the
  boolean-fallback case omits `severity` there but lists it in `validationResults`.
- Precedence: the rule's `message` wins over a result object's own, which stays when the rule has
  none (`test_validation_result_multiple_rules_preserve_order` demands it; the protocol text says the
  reverse). `code` and `severity` of the object stand; severity defaults to `error`. This refines
  design section 9, which had the object's message win.
- A condition waiting on an agent call (`pending`) has not failed: it adds no result. Task 12 owns
  the settled-call refresh and `test_rpc_ui_check_agent_error_invalidates_rule`.
- A non-object condition value (and an object without a boolean `valid`) counts as `coerce::boolean`
  of it; a failure carries the rule's message and severity `error`.
- `email` (a2ui-catalog-basic) now returns `{valid: false, code: "INVALID_EMAIL", message}` on
  failure, as the validate fixtures expect. The two versionless `email` failure cases moved to a new
  `versionless.toml` group with a `when_false` field set merged into the wrapped expectation.
- Skips removed: `reactive_check_props_on_node` and the six `test_validation_result_*` cases;
  `nodes_upgrade.toml` copy of `reactive_check_props_on_node` is now `task = 7`. The `resolve_nodes`
  `nodes` assertion accepts `isValid`, `validationErrors`, `validationResults`, `validationResult`.
- Task 10 is complete. Its review added tests for the pending, templated, refused, no-condition and coerced cases, one `validation_matches` helper in the harness, and the design section 9 rewrite.

## Amendments from Task 11, slice 1 (t-2082)

Slice 1 is node metadata. `invoke`, the harness `invoke` op with its `events` and `functions`
assertions, and the action-write node refresh remain.

- `Builder::fill` sets `Node.metadata` from the component's `metadata` key as sent, before the type
  lookup, so an unknown-type node carries it too. It is not a prop (the catalog does not list it).
  An update omitting it clears it; `Updated::between` already compared it, so a metadata-only update
  emits `metadata: true` with no prop. Tests: `processor/metadata_tests.rs`.
- Skips removed: `metadata_only_update_emits_metadata_not_props`, `metadata_and_props_update_together`,
  `metadata_cleared_when_update_omits_it`.
- Remaining for Task 11: `MessageProcessor::invoke` (`NotAnAction` variant, scope from the node's
  data path and template index, `metadata` as `Gesture` extensions), the harness `invoke` op and
  `events`/`functions` assertions (with `catalogId` aliasing for invoke steps), the node refresh after
  action writes (`processor/actions.rs` `finish_step`/`keep_writes`), and the skips
  `dispatch_time_event_context`, `function_action_without_event`, `invoke_action_with_dispatch_metadata`
  plus the `nodes_upgrade.toml` copies tied to them.
- `refresh_node` skips only a pending node now, so an unknown-type node follows metadata updates too.

## Amendments from Task 11, slice 2 (t-2082)

Slice 2 is `MessageProcessor::invoke` (`processor/invoke.rs`).

- It reads the node's `Prop::Action`, builds `ActionScope::new(node.data_path, node.items.last())`,
  fires `dispatch_action` for the node's component id with `Gesture::user()`. `options` is the
  renderer's metadata envelope `{"extensions": {...}}` (the fixtures' `metadata:`); only
  `extensions` is read. A non-object `options` or non-object `extensions` is `InvalidAction`; a bad
  extension key is refused by `dispatch_action` as before.
- New `ProcessFailure::NotAnAction { property }` (`Validation`, `ValidationFailed`, "Property '<p>' is
  not an action"), also for a missing property. Unknown surface and node reuse `SurfaceNotFound` and
  `NodeNotFound`, with the surface id on the error.
- `invoke` does not drain `take_changes` yet: it returns what `dispatch_action` returns. The drain
  comes with the action-write node refresh in the next slice.
- Remaining for Task 11: the node refresh after action writes (`actions.rs` `finish_step` /
  `keep_writes`; `invoke` then drains the changes), the harness `invoke` op with `events` and
  `functions` assertions (and `catalogId` aliasing for invoke steps), and the skips
  `dispatch_time_event_context`, `function_action_without_event`,
  `invoke_action_with_dispatch_metadata` with their `nodes_upgrade.toml` copies.

## Amendments from Task 11, slice 3 (t-2082)

Slice 3 is the harness `invoke` op (`handlers/nodes/dispatch.rs`).

- `invoke` reads `node`, `property` and an optional `metadata` envelope, and calls
  `MessageProcessor::invoke`. A step's `expect` gains `events` and `functions`; a step that lists
  none expects none sent and none opened. An event lists `name`, `source_component_id`, `context`
  (absent means `{}`) and `metadata` (absent means none sent); each message sent must be an
  `action` and validate against `renderer_to_agent.json`.
- `functions` has one observable: the basic `openUrl`. The harness registers a recording
  `UrlOpener` (`Opened`, through the new `harness::basic_registry_with`) and reports each opened URL
  as `{name: openUrl, args: {url}}`; the list is compared in order.
- The v0.9.1 upgrade renames a `functionCall`'s `call` to `@call` (the v1.0 key), so
  `function_action_without_event` runs as a derived copy.
- Skips removed: `dispatch_time_event_context`, `function_action_without_event`,
  `invoke_action_with_dispatch_metadata`; their `nodes_upgrade.toml` copies are `task = 7`.
- `catalogId` aliasing for invoke steps was not needed: none of the three cases names a catalog id;
  the slice 2 and slice 9 notes that invoke steps need it are closed.
- The md says declared functions are recorders and no URL is opened; the harness departs from it
  and really calls a recording opener for `openUrl`. A `functions` entry naming another function is
  refused. `Opened` is drained after the initial resolution, which must open nothing.
- The upgrade renames `call` only under an action's `functionCall`; a nested or dynamic `{call: ..}`
  keeps it and fails loudly on the copy.
- Outbound messages that are no `action` (function responses, `callAgentFunction`) are refused only
  in an `invoke` step; other ops leave them to the cases that expect them (Task 12).
- Remaining for Task 11: the node refresh after action writes (`actions.rs` `finish_step` /
  `keep_writes`, and the wake path), after which `invoke` drains `take_changes`. No conformance
  skip depends on it.

## Amendments from Task 11, slice 4 (t-2082)

Slice 4 is the node refresh after action writes; it completes Task 11.

- `write.rs` gains `refresh_written` (the refresh and its undo, taken out of `apply_write`);
  `actions.rs` `finish_step` and `keep_writes` call it through `write_refreshed`, and what a refresh
  sends or reports joins the dispatch outcome. A refresh that meets a template error restores the
  write and fails the run's step as a failed write does.
- `invoke` drains `take_changes` into `Outcome::changes`; `dispatch_action` and `gesture` still leave
  the node changes queued for the next drain. A run resumed by an answer refreshes nodes through
  the same path (`keep_writes`, `finish_step`) and `handle` drains the changes into its outcome.
- Tests: the failed-step and failed-wake kept writes refresh their readers; a refused refresh undoes
  the write, reports the error and queues nothing.
- `ChangeSet::paths` still reports `updateDataModel` and `write` only (line 320 stands).
- Test: `invoke_refreshes_the_nodes_that_read_what_the_action_wrote` (the `nodes_tests` catalog
  gained a `store` function).

## Amendments from Task 12 (t-2083)

Task 12 is done in one slice: the settle refresh and the `uiBindingScenario` handler.

- `settle_response` reads the key of the shared call (`PendingCalls::key_of`, taken before the
  settle), then `refresh_settled` refreshes `NodeTree::waiting_on(key)` with `Pass::Again` through
  `prepare_nodes`/`commit_nodes`, before the waiting runs wake. `prepare_nodes` takes a `Pass`; the
  `Recorder` gains `keeping_failures`, which answers a cached failure as reported, so a failed
  answer sends no second call (`Pass::First` stays the other callers' behaviour). `waiting_on` is no
  longer `cfg(test)`.
- Only an answer or a failed answer refreshes nodes. A timeout, a cancellation and a disposal cache
  nothing, so refreshing would send the call again at once; those nodes stay pending until another
  write refreshes them. A refresh the tree refuses after the answer (a template the answer makes
  unparsable, the node limit) cannot undo the settled call: its error joins the outcome and the
  nodes keep their last props.
- `Evaluation.failed` and `Resolved.failed` (new, `pub`): a call ended on a failure reported before
  (an error raised by any other evaluation stays in `errors` and does not set it). A node binding
  whose call failed is `null` whatever its kind, as a pending one is
  (`test_rpc_ui_binding_agent_error_resolves_null` demands `null` where the string coercion would
  give `""`); any other error keeps the Task 6 coercion (`""`, `false`), pinned in `nodes_tests.rs`.
  This closes the settle half of the Task 6 and Task 8 notes above. A node refreshed later by a
  write, an action or `updateComponents` uses `Pass::First`, so it still sends a cached failure's
  call again: that stays the retry rule.
- Harness: `handlers/rpc/binding.rs` runs `uiBindingScenario` on the basic catalog under
  `catalogId`, relaxed rules and `with_nodes(true)`; it reuses the `uiActionFallbackScenario`
  helpers (`check_sent`, `answer`, `check_answer`) and the `snapshot` reads. `observe`,
  `initialValue`, `resolvedValue`, `siblings` and `validationResult` are checked when named.
- Skips removed: `test_rpc_ui_binding_agent_error_resolves_null`,
  `test_rpc_ui_binding_triggers_call_agent_function_async_resolution`,
  `test_rpc_ui_check_agent_error_invalidates_rule`. The schema-only routing case had no skip left
  (Task 3 removed it), and `handlers/routing` already reaches `evaluate_reactive`. The last
  `t-1689` mention in crate docs (conformance `ARCHITECTURE.md`) is gone; Task 13 still audits
  `skips_tests.rs`.

## Amendments from Task 13 (t-2084)

Task 13 is done in one slice.

- `fuzz_nodes` drives a node-resolving `MessageProcessor` with messages joined by NUL (strict or
  permissive rules by input length parity, agent routing on, no call answered). After each message,
  refused or not, `a2ui_fuzz::node_tree` (tested in `fuzz/src/lib_tests.rs`) checks every child is
  held, no node is reached twice, `Resolved` and `Pending` match the surface's components, and a
  `root` component has a root node; the run repeats identically. The Task 2 fuzz invariants on
  depths and the first offender stay with the seeded differential test (design section 11 says
  so); the tree oracle is what a processor-level target can reach. It walks from the root only, so
  a leaked node is not seen. Two processors take the input in lockstep, comparing errors and trees
  after each message. Each fault of `check_tree` has a failing-case test. Seeds: each example
  file's messages as one sequence, and the action messages as one more, each at both parities.
- Audit: `skips.toml` has no `t-1689` reason and the `[actions]` table holds only the Plan 6
  entries; `skips_tests.rs` no longer lists `t-1689` as an accepted mark. The leptos design's
  lines 93, 103 and 112 describe the node tree and `ChangeSet` as they are. Both `ARCHITECTURE.md`
  files of the crates already described Plan 5; the fuzz one names the new target.

## Amendments from the final review (owner decisions, 2026-12-07)

See the design's "Owner decisions (2026-12-07)". `View::Resolved` strictness (t-2093) and the uniform
validator failure shape (t-2094) move to follow-up tickets before 0.5.0. A write that changes nothing keeps
reporting no path. Every public `MessageProcessor` method that returns an `Outcome` (`handle`,
`handle_batch`, `write`, `invoke`, `dispatch_action`, `gesture`, `call_agent`, `remove_component`,
`cancel_surface_calls`, `expire`, `dispose`, `dispose_surface`) merges and clears the carried outcome of a
failed batch on `Ok`; on `Err` it stays carried. Within a message (`deleteSurface`) it is not delivered
midway.
