# a2ui-rs Plan 5 design: node resolution, templates, checks, ChangeSet, linear scaling

Status: approved by the owner on 2026-12-06 (see Owner decisions). Oku ticket t-1689 (project `slider`).
Parent: Plan 4b (t-1710, PR #26, merged). Next: Plan 6 (t-2027, `a2ui-leptos`); the Plan 4b review
follow-ups are t-2054.

## Intent

Plans 1-4b built a renderer-side runtime that validates, stores and evaluates: a `Surface` holds
component JSON maps in arrival order, `Evaluator` evaluates one value, `dispatch_action` fires an
action. No code answers what a renderer asks: *what is on this surface now, with every binding
resolved, and what changed since I last looked?* Plan 5 answers it: the framework-independent
**node tree** (upstream's `node_resolution.md` contract), the **template expansion** and **checks**
it needs, the **`ChangeSet`** that tells a host what changed, and the **incremental topology** that
keeps message processing linear in the surface's size. Plan 6 (`a2ui-leptos`) maps this output onto
signals and DOM; nothing in Plan 5 knows a UI framework, nothing in Plan 6 re-implements resolution.

## Goals

- **G1 Node tree.** A processor built `with_nodes(true)` resolves every surface from the end of its
  `createSurface`. `root`, `node` read a tree of `Node`s: definition id, instance id, type, `state`
  (`Resolved`, `Pending`, `UnknownType`), `data_path`, props (`Prop`), metadata, validation.
  `dispose` and `deleteSurface` destroy a tree, each node once.
- **G2 Templates.** `{componentId, path}` expands to one node per array item, each in its own data
  scope; relative paths and `@index` evaluate there; instance ids are `{id}_{index}` per enclosing
  template (`item_index_0`, as `validate` snapshots assert).
- **G3 Checks.** `checks` give `is_valid`, `validation_errors`, `validation_results`,
  `validation_result` on the node (boolean fallback to the rule's `message`; severities
  `error`/`warning`/`info`; declaration order; a dynamic object return is read as a result).
- **G4 ChangeSet.** `Outcome.changes: ChangeSet` lists node created / updated / destroyed per
  surface and the data paths written. Granularity is **one message, one write, one settle**: inside
  it a node appears once; across a batch entries append in order (Decision 125).
- **G5 Identity.** A node keeps its `NodeId` while definition id, type and scope hold. A type change,
  a pending child that resolves, or a removed item replaces or destroys it; a destroyed id is
  reported once and never reused.
- **G6 Reactivity.** A data write refreshes the nodes whose bindings read a changed path; a `Settled`
  call refreshes the nodes that named it (`Pass::Again`); `updateComponents` refreshes replaced
  definitions and their parents.
- **G7 Nested defaults.** `validate_args` fills `default` at every depth.
- **G8 Linear scaling.** `n` one-component messages take time linear in `n` (`measure_growth`,
  `max_ratio` 8 for `n` against `4n`) under every rule set including composition, and so does
  appending `n` children to one container.
- **G9 Conformance.** `resolve_nodes` and `measure_growth` leave `[actions]`; every
  `// MVP: t-1689` marker goes; the case skips in "Conformance" turn on.

## Non-goals

A UI framework, DOM, signals, accessibility (Plan 6). A wire view of the tree. v0.8 to v0.9.1
catalogs (a2ui-rs is v1.0 only). Catalog node behaviour (a `Button` click: Plan 6 calls `invoke`).
Key-based template identity (upstream identifies items by position).

## Anti-goals

- **No callbacks.** No async, I/O, retained closures or randomness in the runtime; changes are
  returned or drained (Decision 116).
- **No whole-surface pass per message** after Task 2, except where the message itself is that big.
- **No `Cyclic` node state:** Decision 71 refuses cycles before storage, so no input reaches it
  (Decision 120, owner decision 2).
  Plan 6 re-checked it and kept it absent (its decision 135, task T2 dropped): the renderer needs
  no `Cyclic` state either, and `cyclic_component_reference_same_scope` stays skipped.
- **No dual-mode snapshot** in `validate` (resolved or raw): one mode, chosen by an audit (Task 6).

## Constraints

AGENTS.md: no serde, no I/O or async, injected `Clock`, no randomness, wasm32-ready; `Error` within
128 bytes (new failures are `ProcessFailure` variants, with a size test in each task that adds one);
files under 500 lines (hard 1000); `ARCHITECTURE.md` at most 50 lines (Task 0 compacts first);
sibling `_tests.rs`, speculoos, rstest, names `unit_scenario_result`; `just check`; vendor only
through `vendor/sync.sh`; ADR-015. New public types: `Clone + PartialEq + Debug`,
`#[non_exhaustive]` on every struct and on `NodeState`, `NodeChange`, `Severity`; `Prop` is
deliberately exhaustive (a renderer must handle every kind); `NodeId` is `Copy + Eq + Hash + Ord +
Debug` with an opaque accessor. New names are re-exported in `lib.rs` and its crate doc.

## Owner decisions (2026-12-06)

The owner accepted every recommendation of the seven open questions.

1. **The 24 v0.9.1 `resolve_nodes` cases** replay on v1.0 through a mechanical upgrade in the
   harness. The upstream cases stay skipped (they are v0.9.1); derived copies run, are listed in
   `nodes_upgrade.toml`, and are not recorded in the executed-case manifest.
2. **`cyclic_component_reference_same_scope`** stays skipped with a Decision 72 reason: no `Cyclic`
   node state, the processor never stores a cycle.
3. **Node resolution is switched on by `with_nodes(true)`**: every surface is resolved from its
   `createSurface`, so `inline_create` cases attach the resolver before the batch's components.
   Default off.
4. **Changes are delivered in `Outcome.changes` plus a `take_changes` queue**, so a failed
   `handle_batch` loses nothing.
5. **`remove_component` is public**, documented as model-level, subject to Decisions 71-73.
6. **`evaluate_reactive`, `Pass` and `Resolved` stay public** as the root-scope primitive beside a
   scoped sibling that nodes use.
7. **One plan of 14 tasks**; Tasks 0-3 land first on the same branch, in order.

## Owner decisions (2026-12-07)

The owner answered the four final-review questions.

1. **`View::Resolved` strictness** in `a2ui-conformance` is a follow-up, t-2093, before 0.5.0; not in this PR.
2. **A uniform validator failure shape with catalog messages** is a follow-up, t-2094, before 0.5.0; not in
   this PR.
3. **A write that changes nothing reports no path** in `ChangeSet.paths`. The current behaviour stays.
4. **The carried outcome of a failed batch** (`MessageProcessor::unsent`) is delivered by the next call of
   any kind that returns an `Outcome`, `write`, `invoke`, dispose and expire included, not only
   `handle*`. A call that fails leaves it carried. There is no `take_unsent` API.

## Review amendments (second docs review, 2026-12-06)

These bind the tasks and override any earlier line of this design that disagrees.

- **Refresh and the data candidate.** The delta is computed against the surface after a tentative
  write (`set_undoable`), then committed, or undone on refusal. Evaluation inside a delta runs the
  router in record-only mode: the calls it wants are returned in the delta and registered, and their
  `outbound` queued, at commit only. A refused message therefore sends no call (test in Task 7).
  Borrows go through direct field access (a `Parts<'a>` struct of the processor's disjoint fields).
- **Incremental cycle and depth checks** search from the added edge's target for its source, and are
  bounded by the affected set, never by the closure of the re-sent component. Added and removed
  component ids are seeds too (a newly stored id with live in-edges). `Graph` keeps ordered sets for
  dangling and unreachable offenders (depth is checked on every commit, so there is no too-deep set), so a strict message after a relaxed one still names
  the first offender; the differential test varies rules between messages and runs message
  sequences (add, replace, remove, re-add). `Graph` takes precomputed edges and is catalog-free.
- **G8 shape.** The scaling inputs are upstream's: the container sent once, then one message per
  child. G8 is claimed with `with_nodes(false)`; with nodes on, a parent refresh is O(children) per
  child arrival and that limit is documented, not claimed linear. Scaling assertions in tests use
  operation counters, wall-clock timing stays in `just perf`.
- **Surface storage.** `Surface` components become a sequence-keyed map (positions released on
  removal, re-added ids append); Task 2 owns that rewrite and its consumers (`Merged`, composition,
  topology). Removal is exercised in Task 2 through `Surface`/`Graph::remove`; the public
  `remove_component` and the `outcome.rs` and `composition.rs` MVP markers belong to Task 7.
- **Naming.** The per-surface teardown is `dispose_surface`; `MessageProcessor::dispose` (every call)
  is unchanged. `ScopeSpec` is `pub(crate)`. `NodeTree`, `Delta` and `refresh` are `pub(crate)`; the
  public node API is Node, NodeId, NodeState, Prop, Validation, CheckResult, Severity, ChangeSet,
  NodeChange. `NodeId` comes from a processor-level counter (never reused across surfaces; a delta
  reserves ids and a refusal burns them). `Prop::Binding` is `#[non_exhaustive]`. The per-node
  template index is a path of indices. `Watchers<K>` gains `K: Clone + Ord` bounds.
- **Changes.** `handle_batch` leaves changes queued until the final `Ok`, so an `Err` loses
  nothing, and keeps the calls, settled calls and errors of its applied messages for the next
  `Ok`; `ChangeSet::merge` only appends, and coalescing (one `Updated` per node per refresh,
  `Created` then `Updated` kept) lives in the delta. A write that changes nothing reports no path.
  A disposed surface resolves no tree until `deleteSurface`. A template's node reads its array's
  shape (`Write::changes_shape`), so a write below an item refreshes only the item's nodes. The tree of a new surface is built, and `NodeLimit` checked, before
  the surface is inserted; `NodeLimit` is checked while expanding, not after.
- **Budgets.** The conformance `ARCHITECTURE.md` was 50 lines including blanks; Task 0 frees 12 in
  each. Hooks in `processor/mod.rs` are one-line call sites into `nodes.rs`/`changes.rs`;
  `surface/graph` is a directory (`mod`, `delta`, `relax`) with the old checks as a `cfg(test)` oracle
  in its own file. Task 6's audit is read-only and may run any time before it.

- **Ownership gaps closed.** Task 6 owns binding resolution through `evaluate_scoped` (so Task 8's
  `@index` and Task 9's formatString cases rest on it), the conformance `validate` snapshot switch
  (`handlers/surfaces.rs` reads nodes; `isValid`, `validationErrors`, `validationResults`,
  `validationResult` join `SURFACE_KEYS`) and the `UNKNOWN_COMPONENT_TYPE` `ErrorCode` variant with
  its size test; each task adding a `ProcessFailure` variant (`NodeNotFound`, `NotWritable`,
  `NotAnAction`, a missing component for `remove_component`) extends the size test. Task 7 owns
  `ChangeSet: Default`, the `Outcome::merge` update, `created_surfaces`/`deleted_surfaces` tests, the
  harness recorder functions, the `update_components` op, and the upgrade rules of owner decision 1
  (swap the v0.9.1 catalog for the v1.0 basic one, rewrite `{path: x}` to `{"@path": x}`, `v0.9`
  envelopes to `1.0`, v0.9 child shapes to v1.0; `nodes_upgrade.toml` names each derived copy, its
  fixture and its task; the harness classifies a `resolve_nodes` case through its `fixture:`).
  Task 12 owns the `uiBindingScenario` handler (replacing the "needs node resolution" error and its
  test); the schema-only routing case depends on Task 3 alone. `metadata` maps to `Gesture`
  extensions through `invoke`'s `options`. Task 13's audit also covers the `t-1689` mentions in
  `a2ui-conformance/ARCHITECTURE.md`, `handlers/routing.rs` and `handlers/rpc/mod.rs`. The 13
  `resolve_nodes` cases the inventory did not name are assigned in the plan's per-case table.

## Design

### 1. Layout

```
a2ui-runtime/src/
  node/              tree, Node, Prop, NodeId, resolve, refresh, watch, validation
  surface/graph.rs   stored adjacency, parents, depth, positions: incremental topology
  catalog/walk.rs    the shared schema walker (slots and props are two visitors)
  catalog/props.rs   PropKind per property
  processor/changes.rs, processor/nodes.rs
```

`MessageProcessor` holds `trees: BTreeMap<String, NodeTree>` parallel to `surfaces`: resolution needs
the catalogs, functions, calls and clock the processor owns, and it mutates the tree, while `Surface`
stays a read-only view of protocol data. `Graph` lives on `Surface`: it is protocol topology. A tree
is dropped in `delete_surface`.

### 2. The processor API

```rust
MessageProcessor::with_nodes(self, on: bool) -> Self        // default off
fn root(&self, surface: &str) -> Option<NodeId>
fn node(&self, surface: &str, id: NodeId) -> Option<&Node>
fn dispose(&mut self, surface: &str) -> Outcome             // destroys the tree, detaches it
fn write(&mut self, surface: &str, id: NodeId, property: &str, value: Value) -> Result<Outcome, Error>
fn invoke(&mut self, surface: &str, id: NodeId, property: &str, options: Option<Value>) -> Result<Outcome, Error>
fn remove_component(&mut self, surface: &str, id: &str) -> Result<Outcome, Error>   // owner decision 5
fn take_changes(&mut self) -> ChangeSet                      // owner decision 4
```

`write` and `invoke` on an unknown surface, node or property are refused with a `ProcessFailure`
(`SurfaceNotFound` exists; `NodeNotFound`, `NotWritable`, `NotAnAction` are new). With `with_nodes`
off, `root` is `None` and nothing changes from Plan 4b. With it on, a surface's tree is built when its
`createSurface` (inline data and components included) commits; a batch that creates, fills and updates
a surface yields `Created` then `Updated` for the root, which is what `created_emissions` counts.

### 3. The node

```rust
#[non_exhaustive] pub struct Node {
    pub id: NodeId, pub component_id: String, pub instance_id: String,
    pub kind: Option<String>, pub state: NodeState, pub data_path: Pointer,
    pub props: Vec<(String, Prop)>,   // declaration order; not `component`, `id`, `checks`, `metadata`
    pub metadata: Option<Value>, pub validation: Option<Validation>,
}
impl Node { pub fn prop(&self, name: &str) -> Option<&Prop> }

pub enum Prop {
    Plain(Value),
    Binding { value: Value, write: Option<Pointer> },  // write Some: a bare `{"@path": p}`, absolute
    Node(NodeId), Nodes(Vec<NodeId>), List(Vec<Prop>), Object(Vec<(String, Prop)>),
    Action(Value),                                     // the action as sent; compared by value
}
```

`Prop::Action(Value)`, not a marker: replacing `event` by `functionCall` must emit
(`function_action_without_event`) while an identical replacement must not (`metadata_only_update`).
Context bindings inside it are not evaluated until `invoke`.
`Validation { is_valid, errors: Vec<String>, results: Vec<CheckResult>, result: Option<CheckResult> }`,
`CheckResult { valid, code, message, severity }`. The tree also keeps, per node and not on `Node`, its
template index (`invoke` needs `Scope::in_template(base, index)`).

### 4. Property kinds (`catalog/props.rs`)

`catalog/walk.rs` is today's `slots.rs` walker extracted behind a visitor; slots and props are two
visitors, so neither file passes 500 lines. `PropKind`: `Binding(DynType)` for a `$ref` to
`DynamicString|DynamicNumber|DynamicBoolean|DynamicStringList|DynamicValue` (the type drives
`coerce`: `dynamic_boolean_coercion_*` needs DynamicBoolean, where `{valid: false}` is `false`),
`Action`, `Checks`, `Child`, `Children` (the existing slots), `Plain`. Nested positions use `SlotStep`
paths. A property the schema does not name is `Plain`.

### 5. Resolution and what it read

`Evaluation` gains `reads: Vec<Pointer>` (absolute paths read as the evaluator goes: path bindings,
`formatString` interpolations, call arguments, `@index` bases) and `calls: Vec<CallKey>` (agent calls
the router served or sent). A node stores both. A scoped sibling of `evaluate_reactive`
(`evaluate_scoped(surface, value, ScopeSpec, Pass)`) lets nodes evaluate in a template scope;
`evaluate_reactive` is its root-scope case (owner decision 6).

`Watchers<K>` gains `unwatch(&K)` and a pointer-prefix index, so a write finds its watchers without
scanning all of them and a re-resolved node drops its old watches. Template expansion watches the
array's length and keys, not its items, so a parent does not refresh on every item write.

- `Binding`: evaluated in the node's scope through the router, coerced by its `DynType`; pending keeps
  `null` and the call key. `write` is `Some(absolute)` only for a bare path binding; calls, literals
  and the `formatString` shorthand are read-only.
- `Child`/`Children`: present gives a child node; absent a `Pending` node (relaxed
  `allow_dangling_references`); a type its catalog lacks gives `UnknownType` and
  `UNKNOWN_COMPONENT_TYPE` in `Outcome.errors`, once, when the placeholder is created.
- `Action`: stored as sent.

### 6. Templates and identity

Item `i` of the array at `path` has base `path/i`. Descendants inherit the scope and append the
suffix: `item_index` under `row` item 2 is `item_index_2`; nested templates suffix both indices
(`cell_1_0`). `index_function.yaml` confirms the single-level rule; Task 8 step 1 pins the nested one
before code.

Identity is (parent node, definition id, data path, occurrence): a parent listing a child twice
(`children: [a, a]`) holds two nodes, told apart by occurrence. Appending creates a node; inserting
shifts data under later positions (the node at `/people/1` keeps its id and re-emits, as
`template_membership` asserts); removing the tail destroys those nodes; a non-array expands to nothing.

### 7. Refresh is a pure delta

`NodeTree::refresh(&self, inputs) -> Result<Delta, Error>` builds the new nodes and the change list
without touching the tree; `commit` applies it. The delta is computed against the candidate data and
definitions *before* they commit, and applied after, so a refused write or message (limits, node cap)
leaves tree, watchers and queue unchanged, and nothing can fail after the data commit.
`StateLimits::max_nodes` (per surface; template expansion multiplies) is checked in the delta;
exceeding it refuses the message with `NodeLimit`.

| Event | Effect |
| --- | --- |
| write under a read path | refresh watchers; `Updated` if a prop, metadata or validation differs (`PartialEq`) |
| definition replaced, same type | refresh in place |
| type differs | destroy old, create new; parent `Updated` |
| pending child's definition arrives | destroy placeholder, create node; parent `Updated` once |
| non-root definition removed | destroy node; parent's child becomes `Pending` |
| root removed | the tree is empty (no node); a later `root` creates a new one |
| `Settled` | refresh nodes holding the call key, `Pass::Again` |
| metadata-only update | `Updated { props: [], metadata: true, validation: false }` |

`emissions` of a retained node is its number of `Updated` entries in the step (0 or 1 per message);
the harness counts `Updated` after `Created` for `created_emissions`.

### 8. ChangeSet

```rust
#[non_exhaustive] pub struct ChangeSet {
    pub nodes: Vec<NodeChange>, pub paths: Vec<(String, Pointer)>,
    pub created_surfaces: Vec<String>, pub deleted_surfaces: Vec<String>,
}
#[non_exhaustive] pub enum NodeChange {
    Created { surface: String, node: NodeId }, Destroyed { surface: String, node: NodeId },
    Updated { surface: String, node: NodeId, props: Vec<String>, metadata: bool, validation: bool },
}
```

`ChangeSet::merge` appends in order. The processor queues every change; `Outcome.changes` is the
queue drained when a call returns `Ok`; an `Err` leaves it queued for the next `Ok` or `take_changes`.

### 9. Checks

Each rule's condition evaluates in the node's scope: `true` passes silently; `false` is a failed
`error` result with the rule's `message`; an object with `valid` is read as given, its `code` and
`severity` standing and the rule's `message` winning over its own (Task 10: the fixtures demand it,
the protocol text says the reverse); severity defaults to `error`. A condition waiting on an agent
call has not failed: it adds no result, so the node reads valid until the call settles (Task 12).
`results` holds the failed results in order; `errors` the messages of failed `error` ones;
`is_valid` is "no failed `error`". `validationResult` is the first failed result, compared by the
fields a case names (the boolean-fallback fixture omits `severity` there).

### 10. Writing, actions, metadata

`write` applies `Binding.write` through `write_data` (limits, undo), then refreshes watchers: the
written node emits, and so do siblings reading the path. `invoke` reads the node's `Prop::Action`,
builds the `ActionScope` from the node (definition id, scope base and index) and calls
`dispatch_action`; `metadata` is `ActionDispatchOptions`. Node `metadata` mirrors the envelope's; an
update omitting it clears it. A property the catalog types as an event name is `Plain`
(`event_property_is_not_an_action`, catalog `event_property_catalog_v1_0.json`).

### 11. Incremental topology

State on `Surface`: `Graph { children, parents, positions, depth, unreachable }`.

- `positions`: arrival position per component id, `BTreeMap<seq, id>` plus `id -> seq` (a replaced id
  keeps its position, a removed id's is released, a re-added id appends). Offender order ("first in
  arrival order") reads this, with no sort.
- `parents` is keyed by any id, including ids not yet stored, so the edges of a root listing 800
  absent items go live as each item arrives.
- `depth: id -> Option<u32>`; `unreachable` is an ordered set keyed by position, so the first offender
  is named, not just counted. Decision 73's `was_reached` is `depth.is_some()`.

A message changes the edges of components `S`. The **seed set** is the targets of edges added or
removed (the edge-set diff against stored) plus `S` for cycle detection; the **affected set** is the
forward closure of the seeds, relaxed in topological order with the stored depth of outside parents,
stopping where a depth is unchanged. A message re-sending a container with one more child seeds one
target, not its subtree. Checks keep the existing order (self-reference, dangling, cycle, missing
root, unreachable, depth > 50, then composition on edges with an end in `S` or newly reached) and
each returns the same first offender. `GraphDelta` is built without mutating `Graph`; `commit`
applies it. `Surface::view(staged)` replaces `merged` by overlay lookup, with no sort.

`remove_component(id)` is designed here, not in Task 7: `Graph::remove` seeds the removed id's
children (depth and reachability recomputed); its parents see a dangling edge; the same checks run.
Strict rules refuse a removal that leaves a dangling edge or an unreachable component, relaxed rules
accept it, and a refused removal changes nothing. This closes Plan 3b's marker (a later mutation must
re-run composition).

Equivalence is proven by a seeded random differential test over a small id universe against the
whole-surface checks kept under `cfg(test)` (same error variant, ids, path and cycle ids, for every
rule combination). The fuzz target cannot reach the oracle, so the processor target (Task 13) asserts the node
tree against the surface instead; depths consistent with edges and the first offender in arrival
order stay with the seeded differential test.

### 12. Nested schema defaults

`catalog/validate_args.rs` applies top-level defaults only, and `validate_args_tests.rs` pins that;
that test is inverted. Defaults apply at every depth (`properties`, `items`, `prefixItems`, `allOf`,
`$ref`) to objects the argument has, or whose parent has a default; never inventing a parent.

## Conformance

**`resolve_nodes`** (`handlers/nodes/`): fixture load; a `with_nodes(true)` processor under relaxed
rules; ops `set_data` (an `updateDataModel` message), `update_components`, `remove_component`,
`write`, `invoke`, `process_messages`, `dispose`; assertions `nodes`, `emissions`,
`created_emissions`, `metadata_emissions`, `same_nodes`, `replaced_nodes`, `destroyed`, `data`,
`events`, `functions`, `errors`, plus the distinct-node and snapshot invariants. Addresses
(`root/children/0`) are built by walking the tree. `surface: false` fixtures need nothing special:
the tree appears when the batch's `createSurface` commits.

**`validate` snapshot.** `surfaces.<id>.components` (expanded ids, resolved props) and per-component
`isValid` and the other validation keys come from nodes. Task 6 step 1 audits every currently green
`validate` case: if none expects raw bindings, the resolved snapshot is the only mode and `validate`
builds its processor `with_nodes(true)`; otherwise the plan stops and asks (no dual mode). The audit
also lists cases whose components call the agent, whose outbound expectations must keep holding.

**`measure_growth`**: guide protocol (sizes `n`/`4n`, warmup, 5 alternating runs, medians). The
normal run (`just check`, `just test`, `core.rs`) records each case `skipped` in the manifest with
"timing: run by `just perf`"; `just perf` (guarded by `A2UI_RUN_TIMING=1`) runs and records
`passed`. Thresholds in tests ("ratio at most 6", "visits at 4n at most 5x") are this plan's margins,
not upstream's.

**Skips turned on** (inventory with tasks in the plan): `[actions]` measure_growth, resolve_nodes;
`test_agent_routing_schema_only_function...`; formatString x6, format_currency, format_date, logical,
pluralize, catalog-id override; `@index` x4 and the multi-catalog case; `validation_result` x6;
`uiBindingScenario` x3. Stays: `cyclic_component_reference_same_scope` (owner decision 2), Decision 72
conflicts, `[versions]`. `skips_tests.rs` (`explained` marks, `actions_table_has_only_the_plan_5_and_6_entries`)
is edited by Task 0 and Task 13.

## What Plan 6 calls

| Plan 6 need | Plan 5 provides |
| --- | --- |
| enable resolution | `MessageProcessor::with_nodes(true)` |
| render a node | `root`, `node`, `Node::prop`, `Prop` (owned clones go into signals) |
| a signal per node | `Outcome.changes` / `take_changes`: a `NodeChange` per node, one per message |
| `NodeCtx::write` / `fire` | `write` / `invoke` |
| a call settled | `settle` refreshes bound nodes; the host applies `changes` only |
| unmount | `dispose` |

The leptos design (`docs/specs/2026-11-10-a2ui-rs-leptos-design.md` lines 93, 103, 112: the "id to
component map" surface model, `A2uiHost::handle` consuming `evaluate_reactive`, `ChangeSet` under
`subscribe`) is edited accordingly in Task 13. Plan 6 T20 did so: that design now opens with a
"Superseded by Plan 6" banner.

## Decisions

116 No callbacks: poll plus drain. 117 `NodeId` opaque, monotonic, never reused. 118 Resolution is
processor-level opt-in (`with_nodes`), the tree owned by the processor. 119 `Prop` mirrors upstream's
vocabulary; `Action(Value)`. 120 No `Cyclic` state. 121 `PropKind` typed by dynamic type, from one
walker. 122 Identity is (parent, definition id, data path, occurrence); ids `{id}_{index}`. 123
Checks: failed-only `results`, warnings never block. 124 `Evaluation` reports reads and calls;
`Watchers` unwatch and prefix index. 125 ChangeSet coalesces per message, write and settle, appends
across a batch. 126 Refresh is a pure delta, applied after the data commit. 127 Incremental topology
over a stored `Graph` seeded by the edge diff, with arrival positions; removal designed with it.
128 `measure_growth` is timed only in `just perf`. 129 The executed-case manifest records upstream
cases only; v1.0 replays are not recorded. 130 `StateLimits::max_nodes`.

## Left to the plan

Task order and test names; the nested instance-id rule (Task 8); `validationResult` presence (Task
10); the `validate` audit (Task 6); the `fuzz_nodes` target.
