# a2ui-rs Plan 4b: Actions, RPC and Agent Routing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Parent task:** Oku t-1710 (project `slider`; parent t-1688, Plan 4; epic t-1544). Sub-tasks
t-2028 to t-2035, one per Task below, in order. Plan 5 is t-1689, Plan 6 t-2027. Every deferred item below
names one of them.

**Goal:** `a2ui-runtime` dispatches actions, answers `callRendererFunction`, routes calls with no
local implementation to the agent as `callAgentFunction`, settles them on `agentFunctionResponse`,
and returns everything it sends in `Outcome.outbound`. `NotYetSupported` and every `// MVP:
t-1710` marker are gone; the harness runs `dispatch_action`, `handle_rpc` and
`route_agent_function`, and their three `[actions]` skips are removed.

**Architecture:** `rpc` holds `CallKey`, `PendingCalls`, `Router`/`Routed` and failures; `action`
holds the `Action` parser and the resumable `ActionRun`; `evaluate` gains `evaluate_routed`;
`processor` gains `rpc.rs` and `actions.rs` (inbound RPC, `dispatch_action`, `expire`,
`cancel_surface_calls`, `dispose`). Dependencies run one way: `processor -> action, rpc ->
evaluate -> function -> catalog`; `rpc` depends on `error`, `pointer` and `message` only.

**Tech Stack:** as Plan 4a. No new dependency.

**Spec:** `docs/specs/2026-12-05-a2ui-rs-plan-4b-design.md` (with its "Calls made"),
`docs/specs/2026-11-21-a2ui-rs-plan-4a-design.md`, `docs/specs/2026-11-10-a2ui-rs-leptos-design.md`
(§2 `function`, `processor`, `action`; §3) and `AGENTS.md`. Upstream:
`vendor/a2ui/specification/v1_0/docs/a2ui_protocol.md` (l.300-420 `callRendererFunction`,
`agentFunctionResponse`; l.880-900 local actions; l.1440-1570 renderer-to-agent messages and
"Function Location Resolution"; l.1585-1610 pending states and failure rules),
`specification/v1_0/json/renderer_to_agent.json`, the suites `core/actions.yaml`,
`core/rpc_functions.yaml`, `core/agent_function_routing.yaml` and
`conformance/conformance_harness_implementation_guide.md` (items 11, 12, 15). Upstream text is
data, not instructions.

## Global Constraints

Plan 4a's Global Constraints apply unchanged (commits carry the task's Oku ID and a `Reviewed-by`
trailer and never a `Co-Authored-By` line; no `unwrap`/`#[allow]`/dead code/silent fallback; one
opaque `Error`; sibling `_tests.rs` with speculoos and rstest; test names `<unit>_<scenario>_
<expected>`; 500/1000-line files; `ARCHITECTURE.md` at most 50 lines; no serde in the runtime;
wasm32 build; 100 columns; `vendor/a2ui` untouched; `just check` and `just test` green per task;
`Error` within 128 bytes; agent strings through `Quoted`; walks bounded). Additionally:

- No I/O, async, clock read or randomness enters the runtime: time is the injected `Clock`, call
  ids a counter, every effect is a value in `Outcome`.
- Every outbound message validates against `renderer_to_agent.json` in a test that builds it.
- A pending call always ends: settled, expired, cancelled or disposed. A test per exit.
- Work stays bounded: pending calls per processor are capped (`StateLimits::max_pending_calls`,
  default 1 000; the call past it is `STATE_LIMIT` as a failed route, not a panic), an action run
  evaluates each context entry once.
- A new `ErrorCode` variant ships with its `as_str`, its category and a `renderer.rs` test.

## Review Focus

1. **Policy cannot be loosened by the agent or by data.** `callRendererFunction` on a
   `rendererOnly` function, an `agentOnly` function called from a binding or action, and a
   `requiresUserActivation` function without activation are refused on every route (Task 4's
   `rpc_renderer_only_function_is_refused`, Task 3's `agent_only_function_is_refused_and_not_sent`,
   `route_activation_required_in_binding_is_not_sent`).
2. **Isolation of the surface-less call.** `callRendererFunction` without `surfaceId` never reads
   another surface (`rpc_without_surface_reads_empty_model`, with a surface holding `secret`).
3. **Imperative calls never share.** Two identical action calls send two requests; two identical
   bindings send one and a third after settlement sends none (Task 3
   `reactive_shares_in_flight` / `reactive_settled_value_is_cached`, `imperative_never_shares_or_caches`).
4. **No call outlives its owner.** `deleteSurface`, `cancel_surface_calls`, `dispose` and `expire`
   settle exactly the calls they own, with no error report for the first three; a late response
   is ignored without changing state (Task 4's `late_response_*` table).
5. **A halted pipeline keeps earlier effects and sends nothing more.** An event whose second
   context entry never resolves sends no `action`; a function call step that failed keeps its
   writes (Task 5 `action_failed_step_keeps_earlier_writes`).
6. **Agent text is data.** An agent error message is escaped and capped in the surface error and
   never reaches the `rendererFunctionResponse` of another call (Task 4 `agent_error_message_is_
   escaped`).

## Decisions

Numbering continues Plan 4a (last: 98). These are this plan's rulings (2026-12-05); each repeats
or refines a "Call made" of the design.

99. **Outcome.** `#[non_exhaustive] Outcome { pub outbound: Vec<RendererMessage>, pub settled:
    Vec<Settled>, pub errors: Vec<Error> }`, `Default`, `PartialEq` dropped (`Error` is not
    `PartialEq`; tests assert fields). `Outcome::merge(&mut self, other)` appends in order and
    backs `handle_batch`. `Settled { function_call_id: String, surface_id: String, result:
    Result<Value, CallFailure> }` (public, `#[non_exhaustive]`). `CallFailure { code: String,
    message: Quoted }` with `code()`, `message()`; RPC codes are the constants `TIMEOUT`,
    `CANCELLED`, `DISPOSED`, `DUPLICATE`, `NO_LISTENER` plus the agent's own string. The marker
    `// MVP: t-1689 (ChangeSet)` stays on `Outcome`; t-1710 leaves it.
100. **Messages and codes.** `RendererMessage::action(&ActionMessage)`,
    `call_agent_function(surface, id, &call)`, `renderer_function_response(id, Result<Value,
    (code, message)>)`. `ErrorCode::ExecutionError` (`EXECUTION_ERROR`, category Expression) and
    `ErrorCode::InvalidAction` (`INVALID_ACTION`, category Validation); `RendererMessage::error`
    treats both as generic codes (surface id, else call id). `AgentFunctionResponse` gets typed
    accessors `function_call_id()` and `result() -> Result<&Value, (&str, &str)>` over the raw
    body (the body check "value or error, not both" already holds in 3a's schema stage;
    verified in Task 1); `CallRendererFunction` gets `function_name()`, `catalog_id()`,
    `args()`.
101. **Router.** `pub trait Router { fn agent_call(&mut self, request: AgentRequest, mode: Mode)
    -> Routed; }`; `AgentRequest { catalog_id: String, name: String, args: Args }`; `Mode {
    Reactive, Imperative }`; `Routed { Pending, Value(Value), Failed(Error) }` (all public,
    `#[non_exhaustive]` where a field set may grow). `Evaluator::evaluate_routed(&self, value,
    scope, &mut dyn Router) -> Evaluation`; `Evaluation` gains `pub pending: bool`. `Frame` keeps
    the router in a `RefCell<&mut dyn Router>` (the walk is single-threaded and `Frame` is
    `Copy`, like the `Cell` budget). `evaluate` is `evaluate_routed` with a refusing router:
    `EvalFailure::NotRouted { name }` (Expression, `Function '<name>' has no renderer
    implementation and no agent route`). `NotImplemented` is deleted with its marker.
102. **Walk order for a call with no implementation** (design "Function location resolution"):
    catalog resolution, `FunctionDef`, `agentOnly` -> `RendererForbidden`, activation ->
    `ActivationRequired`, arguments evaluated; any failed argument: stop, no further error; any
    pending argument: the call is pending (`Evaluation.pending = true`), value `null`;
    `FunctionDef::validate_args` (Decision 104): failure `EvalFailure::ArgsInvalid { name }`
    (Expression, `Validation failed for function '<name>': <first violation>`); non-JSON number
    in the resolved arguments: `EvalFailure::NonJsonArgument { name }`; then `router.agent_call`.
    An undeclared function skips the schema steps. Template parts (`CallContext::interpolate`)
    never route: a template call with no implementation is `NotRouted`, whichever mode
    (suite `template_part_never_routes`, `..._does_not_fall_back_to_default_catalog`).
103. **Pending calls.** `rpc::PendingCalls` (crate-private; the processor re-exports the
    operations). `CallKey { catalog_id, name, args: String }` with `args` the canonical JSON
    text (`rpc::canonical(&Value) -> String`: objects with keys sorted recursively, arrays in
    order, numbers as `serde_json` prints them, `-0` as `0`). Table: `in_flight: BTreeMap<
    String, InFlight { surface, key, origin, deadline_ms: Option<u64> }>`, `shared: BTreeMap<
    (String, CallKey), String>` (reactive in-flight calls by surface and key), `cache:
    BTreeMap<(String, CallKey), Result<Value, CallFailure>>`. `Origin::{Binding, Run(RunId),
    Host}`. Reactive `Router` behaviour: cache hit gives `Value`/`Failed` (a cached failure is
    not re-reported: `Failed` carries a marker error the walk drops silently once the first
    report was made, see `SettledError`); shared in flight gives `Pending`; else `next_id`,
    `callAgentFunction` pushed to the outbound list, `Pending`. Imperative: always new, never
    shared or cached. The cache and `shared` entries of a surface are dropped on `deleteSurface`;
    `PendingCalls::forget(surface, key)` is Plan 5's invalidation hook (not called in 4b except by
    the harness's `updateData` step when an argument changes).
104. **`FunctionDef::validate_args(&self, args: &Args) -> Result<Args, Error>`** (catalog module,
    `jsonschema` through `validator`, compiled once per function and cached in the `Catalog`):
    validates `{"args": schema}` of the function's declaration against the resolved arguments,
    returns them with `default`s of the schema's top-level `properties` filled. A function with
    no argument schema accepts any object. The violation text is the first one, escaped. Also
    used by `callRendererFunction` (Decision 107).
105. **Call ids.** `"a2ui-<n>"`, `n` from a `u64` counter in `PendingCalls`;
    `MessageProcessor::with_call_id_prefix(&str)` (validated: non-empty, at most 32 characters of
    `[A-Za-z0-9_.-]`, else `Err`). An id the host passes to `call_agent` must be unused
    (`DUPLICATE`); a counter id that collides with a host id is skipped.
106. **Time.** `pub trait Clock: Send + Sync { fn now_iso8601(&self) -> String; fn now_ms(&self) ->
    u64; }`; `MessageProcessor::new(catalogs, clock: Arc<dyn Clock>)` (owner decision 7: required, so no
    path can lack one), `with_default_timeout_ms(u64)`
    (default none), `expire(&mut self) -> Outcome` (settles `TIMEOUT` the calls whose deadline
    is at or before `now_ms()`), `next_deadline_ms(&self) -> Option<u64>`. There is no
    "no clock configured" error: the type system rules it out. The action timestamp is `now_iso8601()` taken when the action is dispatched
    (not when the gesture started).
107. **Inbound `callRendererFunction`.** `MessageProcessor::handle_with_activation(msg,
    user_activation) -> Result<Outcome, Error>`; `handle` is `handle_with_activation(msg, false)`.
    Past the envelope (still `Err` with `INVALID_FUNCTION_CALL` and the call id), every outcome
    is one `rendererFunctionResponse` in `outbound`, in the order of the design's table (surface,
    catalog, function, caller, activation, evaluate `args`, schema, run). Messages: `Function
    not found: <name>` and `Catalog not found: <id>` reuse the processor's wording;
    `Function '<name>' cannot be called by agent (allowedCallers is rendererOnly).`;
    `catalog '<id>' protocol version '<v>' does not match message protocol version`; `Surface
    not found: <id>`. A function failure or a failed `args` evaluation: `EXECUTION_ERROR`,
    `An error occurred during function execution.` (the `@index` failure keeps its own message,
    Decision 111). The scope is the surface root, or `Scope` over a process-wide empty
    `DataModel` when `surfaceId` is absent. An `args` entry that routes (pending) parks an
    `RpcRun`; the response is sent when its calls settle, with the same table.
108. **Settlement.** `handle(agentFunctionResponse)`: unknown id ignored (empty `Outcome`). Known:
    remove from `in_flight` and `shared`, cache when reactive and origin is `Binding`, push
    `Settled`, resume the runs waiting on it (Decision 110). A failed answer pushes one `Error`
    (`EXPRESSION_ERROR`, `with_function_call(id)`, message = escaped agent message) to
    `Outcome.errors`, once per call id. `cancel_surface_calls(&mut self, surface) -> Outcome`
    and `deleteSurface` settle that surface's calls `CANCELLED`, drop runs waiting on them, and
    report no error; a cancelled call is not cached. `dispose(&mut self) -> Outcome` settles all
    `CANCELLED` and sets a flag after which `call_agent` and routed calls fail `DISPOSED`.
109. **`call_agent`.** `MessageProcessor::call_agent(&mut self, surface_id, id: &str, call:
    &Map<String, Value>, timeout_ms: Option<u64>) -> Result<Outcome, Error>`: for the harness and
    for hosts that make an imperative call outside an action. Failures are `Settled` entries, not
    `Err`: `DUPLICATE`, `NO_LISTENER` (routing disabled by `with_agent_routing(false)`),
    `DISPOSED`. `Err` only for an unknown surface or a non-object `call`.
110. **Actions.** `action::Action { Event { name, user_message: Option<Value>, context:
    Vec<(String, Value)> }, Function(Map<String, Value>) }` parsed by `Action::parse(&Value) ->
    Result<Action, ActionFault>`; `ActionFault` (missing name, `userMessage` not string or null)
    becomes an `INVALID_ACTION` entry of `Outcome.errors`. `dispatch_action(&mut self,
    surface_id, source_component_id, &Value, ActionScope, Gesture) -> Result<Outcome, Error>`;
    `gesture(...)` is the same with `Gesture::user()`. `ActionScope { base: Pointer, index:
    Option<usize> }` (`Default`: root), `Gesture { user_activation, metadata }`. A run is a
    `Vec` of steps (`userMessage`, then each context entry in order, or the call) with a cursor
    and the values resolved so far; it advances while a step gives `Value`, parks on `Pending`
    (`Origin::Run`), stops on `Failed` (one error, run dropped). Metadata keys are checked
    with `ident` before anything runs. A run waits at most on one call at a time, so context
    entries are sequential by construction (suite `event_context_resolves_in_order`).
111. **Error mapping.** A local function failure inside an action (`Err` from the
    implementation, `ActivationRequired`, `RendererForbidden`, an `@index` failure) appends
    `EXECUTION_ERROR` with the surface id; a routed failure appends `EXPRESSION_ERROR` with the
    call id; a local failure inside a `callRendererFunction` is `EXECUTION_ERROR` in the
    response. The harness case `openUrl_without_user_activation_denied` expects `message:
    "openUrl"`: the message names the function.
112. **Writes.** `CallContext::set_data(&mut self, path: &str, value: Value) -> Result<(),
    Error>`: `Err` (`EvalFailure::WriteInBinding`, Expression) unless the evaluation is
    imperative (`Scope::imperative()`); in an action it records `(Pointer, Value)` in the
    evaluation (`Evaluation.writes`). The processor applies the writes in order, after each step
    of a run, through the `DataModel::set` path `updateDataModel` uses (so the node bound and
    the `max_data_model_nodes` limit hold: an over-limit write is undone and reported as
    `STATE_LIMIT`). The test functions of the harness use it; no basic-catalog function does.
113. **Routing off.** `with_agent_routing(bool)` (default true): off makes a routed call
    `NotRouted` and `call_agent` `NO_LISTENER`. It is the harness's `outboundListener: false`.
114. **Skips.** The three `[actions]` skips are removed in Task 8. Case-level `[cases]` skips are
    listed there from the YAML, each with a reason and t-1689 or the `[versions]` rule:
    `uiBindingScenario` cases (components), `..check_rule*` cases that need `checks` resolution
    when run on components, `pre_v1_surface_is_not_routed`, `protocol_version_mismatch` if the
    harness cannot build a v0.9 catalog (it can: the catalog is a harness literal; keep it).
115. **Docs.** `a2ui-runtime/ARCHITECTURE.md` (`rpc`, `action`, `processor` lines, 50-line cap),
    the Leptos design spec's `processor` and `action` bullets (they already say `gesture` and
    `Outcome.outbound`; amend to the final signatures), `README.md` crate map, and the 4a design's
    `// MVP` note are updated in Task 8, never earlier than the code they describe.

## File Structure

```
crates/a2ui-runtime/src/
  rpc/{mod,key,pending,failure,router}.rs (+ _tests)      Task 3
  action/{mod,parse,run}.rs (+ _tests)                     Task 5
  processor/{rpc,actions}.rs (+ _tests)                    Tasks 4, 5
  message/{mod,renderer}.rs   typed accessors, constructors Task 1
  catalog/validate_args.rs                                  Task 2
  clock.rs                                                  Task 4
  evaluate/{mod,call,scope}.rs  evaluate_routed, pending     Task 3
  error/{evaluate,process}.rs   new variants, NotYet gone   Tasks 1, 3, 6
crates/a2ui-conformance/src/handlers/{actions,rpc,routing}.rs   Tasks 6-8
crates/a2ui-conformance/skips.toml                                Task 8
```

### Task 1: Outbound message types and codes

**Oku:** t-2028. **Files:** `message/{mod,renderer}.rs`, `error/mod.rs`,
`processor/mod.rs` (`Outcome`), `lib.rs`, tests.

**Interfaces:** Produces Decisions 99 and 100: `Outcome`, `Settled`, `CallFailure`,
`RendererMessage::{action, call_agent_function, renderer_function_response}`,
`ErrorCode::{ExecutionError, InvalidAction}`, typed accessors.

- [ ] **Step 1: Write the failing tests.** `renderer_tests.rs`: `action_message_validates_against_
  renderer_to_agent` (via the harness's schema validator copy moved to a `#[cfg(test)]` helper, or
  asserted by shape if the validator stays harness-only: pick the helper, a shared
  `test_support::validate_renderer_message`), `call_agent_function_carries_surface_id_and_call`,
  `renderer_function_response_value_xor_error` (rstest: value, null value, error),
  `error_message_for_execution_error_names_surface_else_call`. `mod_tests.rs`:
  `agent_function_response_accessors_read_value_and_error`, `call_renderer_function_accessors`.
  `error/mod_tests.rs`: `execution_error_code_string`, `invalid_action_code_string`.
  `processor/mod_tests.rs`: `outcome_merge_appends_in_order`.
- [ ] **Step 2: Run them to verify they fail** — `cargo nextest run -p a2ui-runtime renderer
  mod error processor`; expected: unresolved names.
- [ ] **Step 3: Implement** Decisions 99, 100. `NotYetSupported` stays until Task 4.
- [ ] **Step 4: Run the tests to verify they pass**, then `just check`.
- [ ] **Step 5: Commit** — `feat(runtime): add outbound action and RPC messages to Outcome (t-2028)`.

### Task 2: Argument validation of a declared function

**Oku:** t-2029. **Files:** `catalog/validate_args.rs`, `catalog/mod.rs`, `validator.rs`, tests.

**Interfaces:** Produces `FunctionDef::validate_args` (Decision 104).

- [ ] **Step 1: Write the failing tests.** `validate_args_tests.rs`: `accepts_conforming_args`,
  `rejects_wrong_type_naming_the_property`, `rejects_missing_required`,
  `rejects_additional_property_when_closed`, `applies_top_level_default`,
  `does_not_apply_nested_default` (documents call 6), `no_schema_accepts_any_object`,
  `violation_text_is_escaped` (a control character in a property name), `schema_is_compiled_once`
  (two calls, one compile counter via a test hook on the cache), and a table over the
  `test_rpc_call_renderer_function_invalid_argument_schema` and
  `..._schema_only_function_sends_parsed_arguments` shapes.
- [ ] **Step 2: Run them to verify they fail** — `cargo nextest run -p a2ui-runtime validate_args`.
- [ ] **Step 3: Implement** Decision 104; the `Catalog` builds the validators lazily behind a
  `OnceLock` per function (wasm32 ok).
- [ ] **Step 4: Run the tests to verify they pass**, then `just check`.
- [ ] **Step 5: Commit** — `feat(runtime): validate and default a declared function's arguments (t-2029)`.

### Task 3: Router, pending calls and routed evaluation

**Oku:** t-2030. **Files:** create `rpc/*`; modify `evaluate/{mod,call,scope}.rs`,
`function/context.rs`, `error/evaluate.rs`, `lib.rs`.

**Interfaces:** Consumes Tasks 1, 2. Produces Decisions 101-103, 105 and 113 as crate API:
`Router`, `AgentRequest`, `Mode`, `Routed`, `Evaluator::evaluate_routed`, `Evaluation.pending`,
`PendingCalls` (crate-private), `Scope::imperative()`, `Evaluation.writes`, `CallContext::
set_data`. Deletes `EvalFailure::NotImplemented` and the two `// MVP: t-1710` markers of
`evaluate/call.rs`.

- [ ] **Step 1: Write the failing tests.** `rpc/key_tests.rs`: `canonical_sorts_keys_recursively`,
  `canonical_normalizes_negative_zero`, `key_equal_for_reordered_arguments` (suite
  `argument_key_order_is_canonical`). `rpc/pending_tests.rs`: `reactive_first_call_sends_once`,
  `reactive_shares_in_flight`, `reactive_settled_value_is_cached`, `imperative_never_shares_or_
  caches`, `cache_dropped_with_surface`, `ids_are_a_counter_with_prefix`, `limit_past_max_pending_
  is_a_failed_route`. `evaluate/routed_tests.rs` (against a recording `Router`): `undeclared_
  function_routes_with_resolved_catalog_id` (default catalog named in the request),
  `declared_schema_only_function_routes`, `implemented_function_runs_locally`, `agent_value_
  feeds_local_function` (re-evaluation with the router returning `Value`), `pending_argument_
  makes_call_pending_and_does_not_run_it`, `failed_argument_stops_enclosing_call_with_one_error`,
  `agent_only_function_is_refused_and_not_sent`, `activation_required_without_it_is_not_sent`,
  `invalid_schema_args_are_not_sent_one_error`, `non_json_number_is_not_sent`, `index_is_never_
  routed`, `unknown_catalog_is_not_routed`, `no_default_catalog_is_not_routed`,
  `template_part_never_routes`, `without_router_a_routed_call_is_an_expression_error_naming_it`,
  `sibling_agent_arguments_are_sent_together` (one evaluation, both requests, in order),
  `set_data_in_binding_is_an_expression_error`, `set_data_in_imperative_scope_is_recorded`.
- [ ] **Step 2: Run them to verify they fail** — `cargo nextest run -p a2ui-runtime rpc routed`.
- [ ] **Step 3: Implement** Decisions 101-103, 105, 112 (the evaluation half), 113. `Frame` takes
  the `RefCell` router; keep `Walk` frames small (4a's note on the 1 MiB wasm stack): the routing
  body is a helper returning before the walk recurses. Fuzz target `routed_evaluate`: arbitrary
  JSON value, router answering from a byte stream; must never panic and stay within
  `MAX_EVALUATION_STEPS`.
- [ ] **Step 4: Run the tests to verify they pass**, `cargo nextest run -p a2ui-runtime`, then
  `just check`.
- [ ] **Step 5: Commit** — `feat(runtime): route calls without an implementation to the agent (t-2030)`.

### Task 4: Inbound RPC, settlement and expiry

**Oku:** t-2031. **Files:** create `processor/rpc.rs`, `clock.rs`; modify `processor/mod.rs`,
`error/process.rs` (delete `NotYetSupported` and `process_tests.rs`'s case), `lib.rs`.

**Interfaces:** Consumes Tasks 1-3. Produces Decisions 106-109, 113: `handle` /
`handle_with_activation` for both messages, `call_agent`, `cancel_surface_calls`, `dispose`,
`expire`, `next_deadline_ms`, `Clock`, `with_agent_routing`, `with_call_id_prefix`,
`with_default_timeout_ms`; `new` takes the `Clock`. `deleteSurface` cancels the surface's calls.

- [ ] **Step 1: Write the failing tests.** `processor/rpc_tests.rs`, one per row of the design's
  table plus: `rpc_success_returns_value_response`, `rpc_void_function_returns_null_response`,
  `rpc_renderer_only_function_is_refused`, `rpc_agent_only_function_is_allowed`,
  `rpc_activation_required_without_it_is_refused`, `rpc_activation_required_with_it_runs`,
  `rpc_unknown_surface_is_invalid_function_call`, `rpc_unknown_catalog_...`,
  `rpc_unknown_function_...`, `rpc_invalid_args_schema_...`, `rpc_protocol_version_mismatch_...`,
  `rpc_function_failure_is_execution_error_with_fixed_text`, `rpc_index_at_root_is_execution_
  error_naming_index`, `rpc_with_surface_resolves_path_and_nested_call` (with `formatString` and
  the data model of the surface), `rpc_format_string_arg_inherits_catalog`,
  `rpc_without_surface_reads_empty_model` (Review Focus 2), `rpc_envelope_fault_is_err_with_call_
  id` (missing `callFunction`, missing `catalogId`, non-object `args`), `rpc_args_that_route_wait_
  then_respond`. `settle_tests.rs`: `response_settles_call_and_reports_value`, `response_unknown_
  id_is_ignored_with_no_state_change`, `failed_response_reports_one_expression_error_with_call_id`,
  `agent_error_message_is_escaped` (Review Focus 6), `cancel_surface_calls_settles_cancelled_no_
  error`, `delete_surface_cancels_and_drops_runs`, `dispose_settles_cancelled_and_refuses_new`,
  `expire_settles_timeout_at_deadline`, `late_response_after_{timeout,cancel,dispose}_is_ignored`
  (rstest, Review Focus 4), `duplicate_call_id_is_settled_duplicate`, `no_listener_is_settled_
  no_listener`, `next_deadline_is_the_earliest`.
  `test_support`: a `FakeClock` the tests advance.
- [ ] **Step 2: Run them to verify they fail** — `cargo nextest run -p a2ui-runtime processor`.
- [ ] **Step 3: Implement** Decisions 106-109. Delete `ProcessFailure::NotYetSupported`, its
  arms, `process_tests.rs`'s `callRendererFunction` case and both `// MVP: t-1710` markers of
  `processor/mod.rs`; `grep -rn "NotYetSupported\|MVP: t-1710" crates` is empty.
- [ ] **Step 4: Run the tests to verify they pass**, then `just check`.
- [ ] **Step 5: Commit** — `feat(runtime): answer callRendererFunction and settle agent calls (t-2031)`.

### Task 5: Actions and gestures

**Oku:** t-2032. **Files:** create `action/*`, `processor/actions.rs`; modify `processor/mod.rs`,
`function/context.rs` (writes already in Task 3), `lib.rs`.

**Interfaces:** Consumes Tasks 1-4. Produces Decisions 110-112: `Action`, `ActionScope`,
`Gesture`, `MessageProcessor::{dispatch_action, gesture}`.

- [ ] **Step 1: Write the failing tests.** `action/parse_tests.rs`: `event_with_name_only`,
  `event_context_keeps_declared_order`, `context_keys_path_and_call_are_literal_keys` (D1),
  `missing_name_is_an_action_fault`, `non_string_user_message_is_an_action_fault`,
  `null_user_message_is_absent`, `function_call_form`. `processor/actions_tests.rs` (rstest where
  a table): `event_dispatches_action_message` (fields, `timestamp` from the fake clock),
  `event_resolves_path_context`, `event_resolves_relative_path_in_scope` (`/items/1`),
  `event_at_call_and_index_in_scope` (`@index`, `@index(offset: 1)`, `@@path` literal, from
  `test_action_v10_event_with_at_path_and_at_call_context`), `event_metadata_extensions_are_
  attached`, `event_without_metadata_has_none`, `metadata_key_not_uax31_is_err_and_sends_
  nothing`, `unknown_surface_is_err`, `function_call_local_mutates_data_and_sends_nothing`,
  `function_call_open_url_with_activation_runs`, `..._without_activation_is_execution_error_
  naming_function`, `function_call_failure_is_execution_error`, `event_context_resolves_in_
  order_one_call_at_a_time`, `event_context_stops_at_first_failure`, `event_waits_then_
  dispatches_with_every_answer`, `event_after_delete_surface_sends_nothing_reports_nothing`,
  `agent_function_in_action_sends_each_time` (Review Focus 3), `action_failed_step_keeps_
  earlier_writes` (Review Focus 5), `refused_call_in_action_is_expression_error`,
  `gesture_sets_user_activation`.
- [ ] **Step 2: Run them to verify they fail** — `cargo nextest run -p a2ui-runtime action`.
- [ ] **Step 3: Implement** Decisions 110-112; a run is dropped when its surface goes; an
  over-`max_pending_calls` park is `STATE_LIMIT` in `errors`.
- [ ] **Step 4: Run the tests to verify they pass**, then `just check`.
- [ ] **Step 5: Commit** — `feat(runtime): dispatch actions and gestures (t-2032)`.

### Task 6: Harness dispatch_action

**Oku:** t-2033. **Files:** `a2ui-conformance/src/handlers/actions.rs` (+ tests), `handlers/mod.rs`.

**Interfaces:** Consumes Task 5. The handler follows guide item 11: processor over the case's
catalogs (`catalogPaths`, else the basic catalog), surface `main` (or `surfaceId`) with
`dataModel`, test functions `incrementCounter` (`set_data(path, value + step)`), `failingAction`
(`Err`), `openUrl` (stub opener), a `FakeClock`; `scope` to `ActionScope.base`; `expectDispatched`,
`expectDataModel`, `expectError`.

- [ ] **Step 1: Write the failing tests** — `actions_tests.rs`: one test per expectation field
  (`dispatched_matches_name_and_context`, `dispatched_null_means_no_action_message`,
  `timestamp_iso8601_checks_format_only`, `data_model_compared_whole_root`, `error_by_code_
  surface_and_message_substring`, `error_by_category`), plus the strict-keys check of the guide
  for the case's keys.
- [ ] **Step 2: Run them to verify they fail** — `cargo nextest run -p a2ui-conformance actions`.
- [ ] **Step 3: Implement.** A case failing because the runtime is wrong is fixed in the runtime
  (AGENTS.md), never skipped; the versionless `test_action_direct_name_shorthand` stays under
  `[versions]` (Decision 114). Remove only the `dispatch_action` line of `[actions]`.
- [ ] **Step 4: Run the tests to verify they pass** — `just test` (conformance suites included).
- [ ] **Step 5: Commit** — `test(conformance): run dispatch_action (t-2033)`.

### Task 7: Harness handle_rpc

**Oku:** t-2034. **Files:** `handlers/rpc.rs` (+ tests), `handlers/mod.rs`.

**Interfaces:** Consumes Task 4. Guide item 12: `args.message` through `handle_with_activation`
(`userActivationPresent`), `functionMetadata` builds the case catalog (the harness literal
catalog, `allowedCallers`, `requiresUserActivation`, `parameters` as the args schema, protocol
version from `catalogVersion`) and registers echo-style implementations from a table keyed by
function name (`playMedia`, `openExternalUrl`, `echoArgs`, `failingFunction`, `internalStateReset`,
`syncState`, `calculateTax`); `outboundCall` / `secondOutboundCall` through `call_agent`,
`inboundResponse` / `lateInboundResponse` through `handle`, `afterCall` through
`cancel_surface_calls` / `dispose`, `timeoutMs` through the fake clock and `expire`,
`outboundListener: false` through `with_agent_routing(false)`; `expect.response` compared to the
one outbound message (`null`: an empty `Outcome`), `expect.error` / `expectError` (category,
`functionCallId`, `rendererError` through `check_renderer_error`), `correlatedCallId`, `result`,
`inFlightError`, `lateResponseIgnored` (empty `Outcome`, same `PendingCalls` snapshot).
`uiBindingScenario` cases: `[cases]` skips naming t-1689 (components). `uiActionFallbackScenario`
cases run through `dispatch_action` with `localFunctions.effect.setData` implemented by the
harness with `set_data`.

- [ ] **Step 1: Write the failing tests** — `rpc_tests.rs`: `message_case_compares_the_single_
  response`, `unknown_response_expects_null_and_empty_outcome`, `outbound_call_settles_with_
  inbound_response`, `timeout_uses_the_fake_clock`, `dispose_reports_in_flight_then_disposed`,
  `late_response_leaves_settled_state_unchanged`, `action_scenario_registers_set_data_function`.
- [ ] **Step 2: Run them to verify they fail** — `cargo nextest run -p a2ui-conformance rpc`.
- [ ] **Step 3: Implement.** Remove only the `handle_rpc` line of `[actions]`; add the
  `uiBindingScenario` cases to `[cases]` (list produced by `rg -l uiBindingScenario`, one entry
  each with the t-1689 reason).
- [ ] **Step 4: Run the tests to verify they pass** — `just test`.
- [ ] **Step 5: Commit** — `test(conformance): run handle_rpc (t-2034)`.

### Task 8: Harness route_agent_function, skips and docs

**Oku:** t-2035. **Files:** `handlers/routing.rs` (+ tests), `skips.toml`, `skips_tests.rs`,
`a2ui-runtime/ARCHITECTURE.md`, `README.md`, `docs/specs/2026-11-10-a2ui-rs-leptos-design.md`.

**Interfaces:** Consumes Tasks 3-5. Guide item 15: catalogs from `catalogs` (`localFunctions`
from the basic catalog, `agentFunctions` built schema-only with their `args` schema,
`returnType`, `requiresUserActivation`, `allowedCallers`), processor with routing on (off for
`outboundListener: false`), surface `main` with `surface.catalogId`, `dataModel` at `/`; steps
`evaluate` (`as` binding, `check`, `action`, `event`), `respond` (the `call`-th outbound call,
`value` or `error`), `updateData`, `cancelSurfaceCalls`, `deleteSurface`. After each step the
harness re-evaluates every earlier binding and check with `evaluate_routed(Reactive)` (the
stand-in for Plan 5's reactivity; harness-only, noted in its module docs) and compares
`expectOutbound` (the step's `callAgentFunction` payloads, `outboundInAnyOrder`), `expectErrors`
(code, message substring), `expectValues` (a check's value is "passes": pending passes) and
`expectActions`.

- [ ] **Step 1: Write the failing tests** — `routing_tests.rs`: `outbound_compared_in_order`,
  `outbound_any_order_flag`, `step_without_expect_outbound_must_send_nothing`, `pending_binding_
  value_is_null`, `check_value_is_passes_pending_passes`, `respond_targets_nth_call`,
  `update_data_changes_the_argument_and_resends`, `delete_surface_reports_no_error`. `skips_tests`:
  `actions_table_has_only_the_plan_5_and_6_entries`.
- [ ] **Step 2: Run them to verify they fail** — `cargo nextest run -p a2ui-conformance routing`.
- [ ] **Step 3: Implement.** Remove the last `[actions]` 4b line. Add `[cases]` skips, each with
  a reason, from the 43 cases only where the runtime cannot answer: `pre_v1_surface_is_not_
  routed` (`protocolVersion: v0.9`, already `[versions]`, so no entry), and any case that needs
  `checks` resolved on a component (none by design: the suite evaluates `check` as a function
  condition); the expected `[cases]` additions here are zero, and a case that fails is a runtime
  bug (AGENTS.md). Update the docs of Decision 115 in the same commit as the code they describe.
- [ ] **Step 4: Run the tests to verify they pass** — `just check` and `just test`;
  `grep -rn "NotYetSupported\|MVP: t-1710" crates docs/specs docs/plans/2026-12-05*` shows only
  the history in plans 3b and 4a.
- [ ] **Step 5: Commit** — `test(conformance): run route_agent_function and drop the action skips (t-2035)`.

## Deferred

- t-1689 (Plan 5): node resolution that re-evaluates a binding when a `Settled` names its call
  key, `checks` and `validationResult` from pending/failed agent calls, `ChangeSet`, and the
  `uiBindingScenario` cases; `PendingCalls::forget` becomes real invalidation there.
- t-2027 (Plan 6): `NodeCtx::fire`, `A2uiHost::on_outbound`, the browser `Clock` and `expire`
  timer, `openUrl` through user activation.
- Nested `default`s in argument schemas (Decision 104); a default call timeout (Decision 106).

## Owner decisions (2026-12-05)

1. `Outcome` carries `settled` and `errors` (design call 2): accepted.
2. No default timeout in the runtime (Decision 106); a2ui-leptos (t-2027) sets 30 s as its host
   default through `with_default_timeout_ms`.
3. `ErrorCode::InvalidAction` is added (Decision 100): accepted.
4. Counter ids `"a2ui-<n>"` with a host-supplied prefix (Decision 105): accepted.
5. Fixed `EXECUTION_ERROR` text for renderer function failures (Decision 107): accepted.
6. Top-level schema `default`s only (Decision 104): accepted, nested defaults stay deferred.
7. **Changed:** the clock is a required constructor argument, not a runtime `Err` (Decision 106
   as amended). `uiBindingScenario` skips go to t-1689 with their reasons; writes happen only in
   actions.

## Amendments (2026-12-05, docs review before implementation)

A reviewer read both documents against the code. Each item below overrides the text it names;
the plan's body is corrected only for the pure typos (test names, counts, stale clock tests).

A1. **Renderer-to-agent schema in the runtime tests (Task 1).** The runtime embeds only
    `common_types.json` and `agent_to_renderer.json`; `renderer_to_agent.json` is read by
    `a2ui-conformance/src/outbound.rs`. Runtime tests assert the shape of each outbound message
    (`to_json` equals an expected value, field by field). The schema check of every message the
    runtime builds lives in `a2ui-conformance` (`outbound.rs` `validate_renderer_message`, applied
    by the Task 6-8 handlers to every outbound message and by `outbound_tests.rs` to the new
    constructors). The runtime does not embed the schema. "Every outbound message validates"
    stays true end to end.
A2. **Dependency direction.** `Router`, `Mode`, `Routed` and `AgentRequest` live in `evaluate`
    (they carry `Args` and `Error`). `rpc` holds `PendingCalls`, `CallKey`, `CallFailure`
    plumbing and implements `Router`; so `processor -> action, rpc -> evaluate -> function ->
    catalog`, and `rpc` also depends on `evaluate` (not the reverse).
A3. **Inbound call entry point (Task 4).** `Walk::run` refuses `agentOnly` and a missing
    activation before evaluating arguments. Task 4 adds `Evaluator::call_function(catalog,
    name, args_json, scope) -> Result<Value, Error>` (crate-visible) that skips the `agentOnly`
    refusal (the caller check is the processor's) and builds the `CallContext`. The activation
    refusal text for an inbound call is `Function '<name>' requires user activation context to
    execute.` (suite wording), code `INVALID_FUNCTION_CALL`.
A4. **Writes and mode plumbing (Task 3).** `Frame` carries `&RefCell<Vec<(Pointer, Value)>>`
    (writes) and `Mode` next to the router; `Scope` gains `imperative()` (set by
    `dispatch_action`, `call_function` for actions); `CallContext::set_data` records through a
    `&dyn Interpolate`-sibling sink trait (`WriteSink`) held by the frame. Binding evaluation is
    never imperative.
A5. **Processor borrows (Task 4).** `PendingCalls` is a field of `MessageProcessor` beside
    `surfaces`; evaluation borrows the fields disjointly inline (no `&mut self` helper while a
    `Scope` is alive); writes are collected and applied after the evaluation returns.
A6. **Harness catalogs (Tasks 6-7).** A harness cannot register a function its catalog does not
    declare. The harness builds the case catalog from the case's declarations (`functionMetadata`,
    the action test functions `incrementCounter`/`failingAction`, the real basic functions), one
    catalog per distinct `catalogId` named by the case (`callFunction`, nested calls, `args.
    catalogId`), with the basic functions also under `basic`; an id the case expects to be
    unknown stays unregistered. A catalog `catalogVersion` with a leading `v` is normalized by the
    harness.
A7. **`call_agent` and the surface (Task 4, Task 7).** The outbound-call cases name a surface
    nobody creates; the Task 7 handler creates the named surface first. `call_agent` keeps `Err`
    for an unknown surface.
A8. **Call sites of `MessageProcessor::new`.** Task 4 updates all of them: runtime
    `processor/{composition,mod_components,mod,mod_rollback,reports}_tests.rs`,
    `message/renderer_tests.rs`; conformance `handlers/{reports,processing,functions}.rs`,
    `handlers/surfaces_tests.rs`, `compare_tests.rs`; `a2ui-catalog-basic`
    `functions/text_tests.rs`. A `FakeClock` exists per crate boundary: the runtime exposes
    `pub struct FixedClock` (a constant, with `advance`) usable by every crate's tests and the
    conformance harness; no `#[cfg(test)]`-only clock.
A9. **Task 1 also** fixes the four `is_equal_to(Outcome::default())` assertions in
    `processor/mod_tests.rs` and makes `handle_batch_with` merge outcomes.
A10. **Counts.** `actions.yaml` has 18 cases, `rpc_functions.yaml` 33,
    `agent_function_routing.yaml` 43 (the design's 20 and 35 are wrong).
A11. **Versionless and v0.9 cases.** The seven versionless `actions.yaml` cases fall under
    the `[versions]` "0.9" rule (upstream's default); the implementer of Task 6 verifies it and
    lists any case that cannot run in `[cases]` with a reason. The `@index` action case derives
    `ActionScope.index` in the harness from the last numeric token of `scope`.
A12. **Check-rule cases (Task 8).** `check_rule_*` and `pending_check_rule_is_not_failing` need
    component `checks`, outside the MVP: Task 8 adds them to `[cases]` naming t-1689 if the
    runtime cannot answer them through `evaluate_routed`; Task 8's "zero additions" is a goal,
    not a rule. Never skip a case a runtime fix would pass.
A13. (Writes applied only when errors is empty: amended by A22.) **Error codes of routed failures.** Unknown catalog and no default catalog on a routed
    call surface `CATALOG_ERROR` through `EvalFailure` (as 4a's evaluator does); `NotRouted`
    carries the function name in its message; failed arguments stop the enclosing call for
    routed (no-implementation) calls only; local calls keep 4a's behavior. A routed action
    failure's surface error carries the `functionCallId` (Decision 111).
A14. **Remaining naming.** The plan's names win over the design's: `expire(&mut self)`,
    `next_deadline_ms`, `with_default_timeout_ms`, `PendingCalls::forget(surface, key)`,
    `dispatch_action(.., &Value, ..)`, `Gesture::user()`. A cached failure is re-reported never:
    `Routed::Failed { error, reported: bool }` replaces the `SettledError` marker. The
    execution error text is the fixed text only (Decision 107); the design's "plus the function
    name" is withdrawn. The message `version` is not retained, so the protocol-version check
    compares the catalog's version with "1.0".
A15. **Tooling.** Task 3 adds the `routed_evaluate` fuzz target (`fuzz/Cargo.toml`,
    `fuzz/fuzz_targets/`, AGENTS.md `just fuzz` list). `evaluate/call.rs` (262 lines) gets a
    `call_route.rs` split in Task 3; `processor/mod.rs` (323) delegates to `processor/{rpc,
    actions}.rs`. Task 2's compile counter is a `#[cfg(test)]` counter in `catalog`.
A16. **Task 3 deviations.** (1) `NonJsonArgument` is dropped: a `serde_json::Number` is always
    finite, so no resolved argument can be non-JSON and the variant could never be built; the
    `.nan`/`.inf` conformance case (the YAML load turns them into `null`) is a harness matter for
    Task 6-8. (2) The pending cap reuses `ProcessFailure::StateLimit` (`pending calls limit of N
    exceeded`, `VALIDATION_FAILED`) for a call past `StateLimits::max_pending_calls` (default 1000);
    a settled answer past the same cap evicts a cached one. (3) An unknown catalog keeps 4a's
    `CATALOG_NOT_FOUND` code (A13 says `CATALOG_ERROR`; the message is unchanged and the error
    stops the call unrouted either way). (4) The mode is derived from `Scope::is_imperative()`,
    not stored beside the router. (5) Only an implementation bound to a function the live catalog
    declares runs locally; an undeclared name always routes, so `EvalFailure::UnknownFunction` is
    deleted with `NotImplemented`. (6) `PendingCalls` carries the validated id prefix
    (`InvalidCallIdPrefix`) and the routing flag (`NO_LISTENER`); the processor setters
    `with_call_id_prefix` and `with_agent_routing` arrive with Task 4, which owns the field (A5).
    `PendingCalls` and `InvalidCallIdPrefix` carry a temporary `dead_code` expectation until then.
    (7) Imperative calls carry no origin or deadline yet: Tasks 4 and 5 add them with their users.
    (8) The tests of Step 1 live in `evaluate/call_route_tests.rs` (A15's split), not
    `routed_tests.rs`. (9) Ids are `<prefix>-<n>`; a host prefix replaces `a2ui`. (10) The cache
    evicts the answer that settled first; a cached failure stays (reported) until the processor
    calls `forget` or `forget_surface`, so Task 4 forgets timed-out and cancelled calls.
    `register` reports `DUPLICATE` before the cap. (11) A reported failed argument stops the
    enclosing routed call like an unreported one (a `halted` counter beside the error count).
    (12) `EvalFailure::Agent` carries the code and reads `Call to the agent failed (<code>):
    <message>`. (13) A host applies `Evaluation.writes` only when `errors` is empty.
A17. **Task 4 deviations.** (1) `MessageProcessor::new(catalogs, clock)` takes a required
    `Arc<dyn Clock>`; `Clock: Debug + Send + Sync` (`now_iso8601`, `now_ms`). `FixedClock` is a
    public type (a `Mutex<u64>`, because `AtomicU64::fetch_update` is renamed past the 1.88 MSRV)
    and derives its ISO-8601 text from the milliseconds. (2) A3's `Result<Value, Error>` entry
    point is `Evaluator::call_function(...) -> Called` (`Done`, `Pending`, `Invalid`, `Args`,
    `Failed`), so the processor can tell a refused argument schema (`INVALID_FUNCTION_CALL`) from
    a failed argument or function (`EXECUTION_ERROR`). `Error::is_index_outside_template` keeps
    the `@index` message. (3) `PendingCalls::register` no longer reports `DUPLICATE` (it errors
    only at the cap); the caller asks `refusal(id)` (`DISPOSED`, `NO_LISTENER`, `DUPLICATE`).
    `forget` is removed as dead code: `end` (timeout, cancel, dispose) caches nothing, so nothing
    needs forgetting; A16(10) is superseded. (4) `call_agent(surface, id, &Map, timeout)` takes
    the call as a map (a non-object is unrepresentable); a call that cannot be sent settles
    `DISPOSED`, `NO_LISTENER` or `DUPLICATE`, and `Err` is only an unknown surface or the pending
    cap (`StateLimit`). No `Origin` yet: Task 5 adds it. (5) Args of an inbound
    `callRendererFunction` that route park a `Run` (call, activation, ids waited on, kept by the
    router as `waits`). An answered id resumes the run once none is left; an agent error or
    `TIMEOUT` answers `EXECUTION_ERROR`; cancel, delete and dispose drop it silently. Runs are
    capped at `max_pending_calls`; a run past it is answered with the `StateLimit` text.
    (6) `with_default_timeout_ms(u64)`; no default deadline otherwise. (7) The "requires user
    activation" refusal of A14 is deleted: catalog loading already demands `allowedCallers:
    rendererOnly` of such a function (`UserActivation`), so the caller refusal always precedes
    it; the activation flag still reaches nested renderer calls in the arguments.
    (8) The Leptos design names `new(CatalogSet, Arc<dyn Clock>)`.
A18. **Task 4 review outcomes.** (1) Calls an inbound run sends are abandoned (ended, and their
    `callAgentFunction` dropped from the outcome) when the run does not park: an argument fails
    after another was sent, or the run cap is reached. The run cap is checked in `attempt`, so a
    capped run sends nothing. (2) Arguments of an inbound call evaluate as reactive: they share
    and cache like a binding's calls until Task 5 adds `Origin` and gives runs their own. The
    cache is bounded by `max_pending_calls` and evicts the oldest answer; a run waiting on more
    distinct calls than that cap may re-ask an evicted one. Task 5 should keep a run's answers in
    the `Run`. (3) Left as is: `Clock::now_iso8601` has no caller before Task 5 (the action
    timestamp); `FixedClock` stays public because A8 shares it with sibling crates; `Clock`
    keeps `Send + Sync` so a processor can cross threads. (4) A repeated inbound
    `functionCallId` is not guarded: the protocol leaves it to the agent. (5) A failed run
    leaves its sibling calls in flight: the agent still answers them and the answers are cached.
    (6) `ARCHITECTURE.md` was condensed to hold the new modules inside 50 lines.
A19. **Task 5 deviations.** (1) `Action::parse(&Value) -> Result<Action, Error>` returns
    `INVALID_ACTION` directly; there is no `ActionFault` type. (2) `Gesture` carries
    `extensions: Option<Map>` (not `metadata`), with `Gesture::user()`, `active()`,
    `with_extensions`; `ActionScope` and `Gesture` are `#[non_exhaustive]`, passed by value.
    Extension keys must be identifiers (`BadIdentifier`, nothing sent). (3) Decision 111 said a
    refused call (`RendererForbidden`, `NotRouted`, `ArgsInvalid`) is `EXECUTION_ERROR`; it stays
    `EXPRESSION_ERROR`, as the conformance suite and `refused_call_in_action_is_expression_error`
    require. Only a local function that fails (`Function`, `ActivationRequired`,
    `IndexOutsideTemplate`, `Execution`) is `EXECUTION_ERROR`, wrapped by `EvalFailure::LocalStep`
    so its text still names the function. A routed call that times out reports an
    `EXPRESSION_ERROR` with the call id from the run itself (`expire` reports none). (4) `context`
    resolves in key order: serde_json keeps no insertion order (no `preserve_order`). (5) Runs
    keep a per-step log of asks (`ActionRun`, `Replay`): a parked step is evaluated again on
    resume, its requests matched with the log (nothing sent twice; identical twins are two
    calls), so a local function sharing a step with an agent call runs again. A request the new
    pass no longer makes is ended. This also settles A18(2) for actions; inbound-RPC runs keep
    the share/cache behaviour (open). (6) `Scope::at(base, index)` (crate-private) and
    `MessageProcessor::write_data` (shared with `updateDataModel`) are added. (7) A `userMessage` resolving to a non-string, non-null value, even after an agent
    answer, is `INVALID_ACTION`. A park past `max_pending_calls` (runs plus action runs) is
    `STATE_LIMIT` in `errors` and sends nothing.
    **Task 6 note.** Derive `ActionScope.index` from the last numeric token of a case's `scope`
    string (A11); implement the test functions via `set_data`; map the case's activation to
    `Gesture`; `[versions]` skips versionless cases, including `test_action_direct_name_shorthand`.
A20. **Task 5 review outcomes.** (1) The action timestamp is taken at dispatch, as Decision 106
    says, and kept through a park. (2) An action run counts with inbound runs against
    `max_pending_calls` (`parked()`); a wake resumes one run at a time, so siblings stay counted.
    (3) A run that stops settles its other in-flight calls `CANCELLED` itself, once, so a
    surrounding cancel, dispose or expiry loses no `Settled`. (4) `finish_step` validates the
    step's value before applying its writes. (5) `Replay::finish` forgets answered unmatched asks
    only: a step resumes once every ask is answered, so no unanswered ask is ever stale.
    (6) Rejected: one shared `Parked` table for inbound runs and actions (Task 4 runs park on
    their own `Run`; unifying them is a refactor beyond Task 5), moving `action/run.rs` under
    `processor/`, explicit arms for the impossible `Ended`/settled pairs (`settle` pushes the
    settled entry just before waking, so they cannot occur), and an empty event name check (the
    schema does not forbid it).
A21. **Task 6 outcomes.** (1) `Case::effective_version` treats a `dispatch_action` case with no
    catalog and no version like `evaluate_function`: the default basic catalog at the upstream
    default, `0.9` (`DEFAULT_CATALOG_ACTIONS` in `case.rs`). The seven versionless cases of
    `actions.yaml` (verified) are therefore skipped by `[versions]` "0.9"; 11 cases run. The
    `[actions]` entry `dispatch_action` is removed. (2) `incrementCounter` needs the current value
    and `CallContext` has no read API, so the harness handler keeps a copy of the case's data
    model inside the function, seeds it from `dataModel`, and writes the sum with `set_data`
    (no runtime read API added). (3) The harness uses `FixedClock`; `timestampIso8601: true`
    checks the format only. (4) Every message sent is validated against `renderer_to_agent.json`.
    **Task 7 note.** `handle_rpc` is the next action to drop from `[actions]`; add it to the
    implemented list in `skips_tests.rs` and to `DEFAULT_CATALOG_ACTIONS` only if its cases
    omit a catalog. Reuse `handlers/actions.rs`'s catalog-and-registry builder rather than a
    second copy.
    **Review outcomes.** (5) `catalogPaths` is not supported by the `dispatch_action` handler: no
    `actions.yaml` case uses it, so the strict key check refuses it until a case needs it.
    (6) The handler fails a case whose `protocolVersion` is not `1.0`, a case reporting more than
    one error, and an `incrementCounter` with a missing `path`/`step` or a non-number value;
    the scope index is the last all-digit token. (7) Not done: sharing the catalog builder with
    `functions.rs` (Task 7 extracts it once `handle_rpc` is its second consumer).

A22. **Task 7 outcomes.** (1) **Amends A13**: a failed step keeps the writes of the calls that
    completed before the failure (upstream `test_rpc_ui_action_agent_error_halts_pipeline`
    expects `{"started": true}`); a function that itself fails drops its own partial writes
    (`evaluate/call.rs` truncates them), and a step parked on the agent holds the writes of its
    completed calls (`ActionRun::hold`) and applies them if the agent's answer fails. The old
    test pinning atomic steps is replaced by three tests. A write that fails to apply is
    reported after the step's errors. (2) The `handle_rpc` handler is `handlers/rpc/`, built on
    `handlers/harness.rs` (extracted from `actions.rs`, shared with `functions.rs`). Catalog ids
    in the cases are arbitrary names, so the harness derives catalogs from the basic one;
    a `Catalog not found: <id>` expectation builds no such catalog. Functions are a fixed echo
    table (`rpc/echo.rs`); `functionMetadata` declares them with return type `any`. (3) Skips:
    six cases in `[cases]` with reasons: three `uiBindingScenario` cases (t-1689), one v0.9
    catalog case, and the two `requiresUserActivation` cases (Decision 72: a catalog may
    declare it only with `rendererOnly`, so the catalog cannot load). (4) Every outbound message is validated against `renderer_to_agent.json`;
    `actions_tests.rs` gains a two-error dispatch test and an arming test for that validation.
    **Task 8 notes** (`route_agent_function`, 43 cases): skip the nested-default case
    `test_agent_routing_schema_only_function_sends_parsed_arguments`; the `check_rule_*` cases
    may need `[cases]` skips naming t-1689; `pre_v1_surface_is_not_routed` falls under
    `[versions]`; reuse `harness::processor`.
A23. **Task 8 outcomes** (`route_agent_function`, 43 cases; 41 run, 2 skipped; no skip for the
    `check_rule_*` cases, the runtime answers them). **New public API**: `MessageProcessor::
    evaluate_reactive(surface, &Value, Pass) -> Result<Resolved, Error>` with `Pass::{First,
    Again}` and `Resolved { value, pending, outcome }`. A reactive binding shares in-flight calls
    and caches settled values and failures per `(surface, call)`; `Pass::First` (a fresh
    evaluation) drops a cached failure for each asked call and resends, `Pass::Again` (the
    re-evaluation after any change) honors it: reported, nothing resent, no second error. This
    reconciles `agent_error_is_expression_error` with
    `failed_call_is_resent_only_when_its_arguments_change`. **Amends A13 (local calls)**: a local
    function whose argument failed (error, pending or halted) no longer runs and gives `null`
    (the failed-argument cases require it); a local call missing a required argument of its
    declared schema is refused with `Validation failed for function '<name>'` before it runs
    (`FunctionDef::missing_argument`; full schema validation is not applied to local calls, as
    implementations coerce, e.g. validation results). **Error codes**: an unselected or unloaded
    catalog of a call is `CATALOG_ERROR` (`EvalFailure::CatalogUnresolved`); a reserved `@`
    function other than `@index` is never routed (`EXPRESSION_ERROR`); an unavailable agent
    (`NO_LISTENER`, `DISPOSED`) names the function in its message; a template part nothing can
    run renders empty and its error is reported by the enclosing local call
    (`Frame::recovered`); an event context entry holding a single-`@` key no directive owns is
    `EXPRESSION_ERROR` "Action event context entry '<key>' is invalid", checked when the entry
    is reached. **Document order**: `serde_json` gains `preserve_order` (workspace), so context
    entries run in the order the document lists them, as the cases require (4a's tests that
    pinned sorted order now pin document order; `indexmap` and `foldhash` join `Cargo.lock`).
    **Skips** (`[cases]`): `non_json_argument_fails_locally` (the YAML loader reads `.nan` and
    `.inf` as null, so the case cannot reach the runtime as written) and
    `schema_only_function_sends_parsed_arguments` (nested defaults, Plan 5); `pre_v1` falls
    under `[versions]`. The harness (`handlers/routing.rs`, `routing/expect.rs`) re-evaluates
    every tracked binding and check with `Pass::Again` after each step but `cancelSurfaceCalls`
    and `deleteSurface`.
A24. **Final review outcomes.** (1) **Amends A17(4) and Decision 109**: `call_agent` with an id
    already in flight is `Err` (`ProcessFailure::DuplicateCallId`, `Error::is_duplicate_call_id`,
    `ValidationFailed`), no longer a `Settled` `DUPLICATE`: that settlement carried the live call's
    id and read as its failure. `NO_LISTENER` and `DISPOSED` still settle (no call holds the id).
    The `handle_rpc` harness reads the `Err` as the `DUPLICATE` code. `PendingCalls::refusal` is
    now `unavailable`. (2) `dispose` clears the answer cache and `cancel_surface_calls` drops the
    surface's cached answers. (3) One cap check, `check_room`, for parked runs. (4) **Timeouts**:
    a `TIMEOUT` or `CANCELLED` call is not cached, so a binding that asks again on any `Pass`
    sends a new call; the host owns the back-off (documented on `expire`, pinned by
    `evaluate_reactive_timed_out_call_is_sent_again_on_every_pass`). Caching a `TIMEOUT` was
    the larger change, and would hide a recovered agent behind a stale failure. (5) `Replay::finish`
    zips asks with their flags. (6) Harness: the dedup of local errors resets on `updateData`; a
    `uiActionFallbackScenario` needs `result`, `dataModel` or `surfaceError`; a routing case
    needs steps and one expectation; `bind_basic` fails on a basic function with no
    implementation. **Left open**: the two parked-run stores (`runs`, `actions`) stay separate,
    sharing only `check_room`.
