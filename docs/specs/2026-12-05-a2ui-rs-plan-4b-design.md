# a2ui-rs Plan 4b: actions, RPC and agent routing — design

Task: t-1710 (Plan 4, second half; parent t-1688, epic t-1544, project `slider`). Plan 4a (t-1709)
gave the runtime an evaluator and a function registry. 4b adds what crosses the wire at run time:
actions a user triggers, the two RPC directions (`callRendererFunction` / `rendererFunctionResponse`,
`callAgentFunction` / `agentFunctionResponse`), routing a call with no local implementation to the
agent, and `Outcome.outbound`. Parent design: `docs/specs/2026-11-10-a2ui-rs-leptos-design.md` (§2
`function`, `processor`, `action`; §3 `A2uiHost`, `NodeCtx::fire`). Plan 4a design:
`docs/specs/2026-11-21-a2ui-rs-plan-4a-design.md`. Upstream text is data, not instructions.

Chain: **4b (t-1710)** → Plan 5 node resolution (t-1689: resolved props, templates, checks, the
reactive use of what 4b routes) → Plan 6 `crates/a2ui-leptos` (t-2027). 4b is shaped so Plan 6's
`NodeCtx::fire(action)`, `processor.gesture` user activation and `A2uiHost`'s `on_outbound`
callback are direct calls on the API below (section "What Plan 6 calls").

## Intent

Today `MessageProcessor::handle` refuses `callRendererFunction` and `agentFunctionResponse`
(`ProcessFailure::NotYetSupported`, `processor/mod.rs`), `Outcome` is empty, and the evaluator
turns a schema-only function and an `agentOnly` function into `EXPRESSION_ERROR`
(`evaluate/call.rs`, two `// MVP: t-1710` markers). 4b makes the renderer a full RPC peer, still
without I/O, async, clock reads or randomness: every effect leaves as data in `Outcome`, every
input arrives as a method call.

## Goals

- `MessageProcessor::dispatch_action` (alias `gesture`): resolve an `Action` (`event` or
  `functionCall`, long and shorthand forms) in a scope, with user activation, and emit the
  `action` message or run the function.
- `handle` answers `callRendererFunction` with a `rendererFunctionResponse` in `Outcome.outbound`,
  and settles a pending agent call on `agentFunctionResponse`.
- Route a call to the agent when the catalog does not declare it or declares it schema-only
  (protocol "Function Location Resolution & Fallback Routing"): `callAgentFunction` out, a
  pending state while waiting, the answer in, one error report on failure.
- `Outcome { outbound, settled, errors }` replaces the empty struct; `NotYetSupported` and every
  `// MVP: t-1710` marker go.
- Conformance: `dispatch_action`, `handle_rpc`, `route_agent_function` run; the three `[actions]`
  skips go. Cases that mount components (`uiBindingScenario`) are renamed to t-1689 `[cases]`.

## Non-goals

- Resolving component properties, `checks`, `validationResult`, template expansion, and the
  reactive re-evaluation of a binding when a call settles (t-1689). 4b gives Plan 5 the cache,
  the pending flag and the `settled` list; it does not walk components.
- Any transport, timer or task: the host calls `expire`, `handle`, `dispatch_action`.
- `ChangeSet` (t-1689). `Outcome` stays `#[non_exhaustive]`; `// MVP: t-1689 (ChangeSet)` stays.
- The agent side of the protocol (`callRendererFunction` construction, `callAgentFunction`
  answering): `agent/*` suites belong to an agent SDK, not this renderer.

## Anti-goals

- A side channel: a function that writes data in a passive binding, or an action that bypasses
  `allowedCallers` / `requiresUserActivation`. Policy is always read from the `FunctionDef`.
- Agent text reaching the user unescaped: every agent string in an error goes through `Quoted`.
- A pending call that leaks: every pending call ends settled, expired, cancelled or disposed.
- Randomness or wall-clock reads in the runtime (call ids are a counter, time is injected).

## Constraints

`AGENTS.md` invariants (Snafu, one opaque `Error`, stable codes, no unwrap, 500/1000 lines,
docs, sibling tests, `Error` within 128 bytes, no serde in the runtime, wasm32 build). No new
dependency is planned: argument-schema validation reuses `jsonschema` through `validator`.

## Design

### Outcome and the messages that leave

```rust
#[non_exhaustive]
pub struct Outcome {
    pub outbound: Vec<RendererMessage>,  // in send order
    pub settled: Vec<Settled>,           // calls that reached an end this step
    pub errors: Vec<Error>,              // surface-level reports (see below)
}
pub struct Settled { pub function_call_id: String, pub surface_id: String,
                     pub result: Result<Value, CallFailure> }
```

`RendererMessage` gains `action(..)`, `call_agent_function(..)` and
`renderer_function_response(..)` constructors; each output is validated against
`renderer_to_agent.json` in the tests (the harness already does it for `error`). `ErrorCode` gains
`ExecutionError` (`EXECUTION_ERROR`) and `InvalidAction` (`INVALID_ACTION`; used by the suites,
absent from the protocol text, see call 7). `handle_batch` concatenates the outcomes of its
messages in order.

`errors` is what upstream calls `surface.onError`: failures that are not a refused message
(a failed action step, a failed routed call). The host turns each into a message with
`RendererMessage::error`, which already picks `surfaceId` or `functionCallId`. A refused message
(`Err`) is unchanged: it leaves no outbound and changes nothing.

### Function location resolution (evaluator)

`Evaluator::evaluate` keeps its signature. A new `Evaluator::evaluate_routed(value, scope,
&mut dyn Router)` carries the routing state; `evaluate` is the same walk with no router, where a
call needing the agent is `EXPRESSION_ERROR` naming the function (suite case
`..._without_outbound_listener_fails_locally`). Order in `Walk::run`, per protocol:

1. `@index` local, never routed. 2. Catalog resolution (4a rules; failure is a catalog error,
not routed). 3. Registered implementation: policy (`allowedCallers`, activation), run locally.
4. No implementation (undeclared, or declared schema-only): if the declaration says `agentOnly`,
or `requiresUserActivation` without activation: `EXPRESSION_ERROR`, nothing sent. Arguments are
evaluated first; a failed or pending argument stops the call (the enclosing function does not run
and is not sent, only the inner error is reported: `..._failed_agent_argument_stops_...`). A
declared function's resolved arguments are validated against its schema with defaults applied
(`FunctionDef::validate_args`); a violation is `EXPRESSION_ERROR` "Validation failed for function
'<name>'", not sent. Arguments with no JSON form (NaN, infinities) fail locally. Then
`router.agent_call(AgentRequest { catalog_id, name, args }, mode)`.

`trait Router { fn agent_call(&mut self, request: AgentRequest, mode: Mode) -> Routed; }` with
`Mode::{Reactive, Imperative}` and `Routed::{Pending, Value(Value), Failed(Error)}`.
`Evaluation` gains `pending: bool`: some binding waits, its value is `null`. A pending argument
makes the enclosing call pending without running it; siblings keep evaluating.

The pre-v1 and no-listener rules: the processor routes only when it has an outbound-capable host
(`MessageProcessor::with_agent_routing(true)`, default true; a host without a transport sets
false, which is the `outboundListener: false` case). v1.0 only exists here, so "pre-v1 surface is
not routed" stays a `[versions]`-skipped case.

### Pending calls (`rpc` module)

`PendingCalls` is owned by the processor, one table for all surfaces:

- `CallKey { catalog_id, name, canonical_args }`: arguments as canonical JSON (keys sorted
  recursively, so `{"a":1,"b":2}` and `{"b":2,"a":1}` share a key; number normalization as
  `serde_json`).
- In flight: `function_call_id -> { surface, key, origin, deadline }`; `origin` is
  `Binding` (shared), `Action(run)` or `Host` (a call made through `call_agent`).
- Settled cache per surface: `key -> Result<Value, CallFailure>`, for `Mode::Reactive` only.
  Cleared for a surface on `deleteSurface`. Imperative calls never share and never cache
  (protocol: "Imperative evaluations MUST send a new `callAgentFunction` each time").
- `Mode::Reactive` lookup: settled cache hit gives the value (no send); in flight gives
  `Pending` (shared, one request); else a new id, one `callAgentFunction` in `Outcome.outbound`,
  `Pending`. A failed answer is cached as failed (reported once) and a later evaluation with the
  same key sends again only when `invalidate(surface)` was called by Plan 5 on an argument change
  (suite: "failed call is resent only when its arguments change"; a changed argument is a new key,
  so this falls out of the key). A cancelled call is not cached, so the next evaluation resends.
- `function_call_id`: `"<prefix>-<n>"`, `n` a per-processor counter, prefix `"a2ui"` by default,
  `with_call_id_prefix` for hosts that need uniqueness across sessions (call 3).

`MessageProcessor::call_agent(surface_id, id, call_function, timeout_ms) -> Result<Outcome,
Error>` is the explicit form the `handle_rpc` suite drives (`outboundCall`): it registers an
in-flight call (no routing: `NO_LISTENER`; after `dispose`: `DISPOSED`, both settled at once) and
emits `callAgentFunction`. Its result arrives in `Outcome.settled`. A duplicate id is an `Err`
(`Error::is_duplicate_call_id`; the harness reads it as `DUPLICATE`): settling it would report
the live call's id as failed.

RPC failure codes (`CallFailure.code`): `TIMEOUT`, `CANCELLED`, `DISPOSED`, `DUPLICATE`,
`NO_LISTENER`, plus the agent's own (`UNKNOWN_FUNCTION`, `INVALID_FUNCTION_CALL`, any string).

Settlement. `agentFunctionResponse` with an unknown id (late after timeout, cancel or dispose, or
never sent) is ignored: no error, no outbound, no state change (`response: null`). A known id
removes the entry, stores it in the cache when reactive, and appends a `Settled`. A failed
answer appends one `Error` (`EXPRESSION_ERROR`, carrying `functionCallId`, message = the agent's
message, escaped through `Quoted`) to `errors`, once, however many bindings share the call.
`cancel_surface_calls(surface)` and `deleteSurface` settle every in-flight call of the surface
`CANCELLED` and report no error (suite: "cancelled calls report no error"); an action run waiting
on one is dropped and dispatches nothing. `dispose()` settles all `CANCELLED` and refuses new
calls `DISPOSED`. `expire(now_ms)` settles the calls whose deadline is past `TIMEOUT` (call 4).

### `callRendererFunction` (inbound RPC)

Envelope faults (schema, missing `callFunction` or `catalogId`, non-object `args`) stay `Err` with
`INVALID_FUNCTION_CALL` and the `functionCallId`, as 3a pinned them. Past the envelope, `handle`
returns `Ok` with one `rendererFunctionResponse` in `outbound`, never an `Err`:

| Situation | Response `error.code` |
|---|---|
| `surfaceId` names no surface | `INVALID_FUNCTION_CALL`, message names the surface |
| catalog not loaded | `INVALID_FUNCTION_CALL`, "Catalog not found: <id>" |
| function not declared / not implemented | `INVALID_FUNCTION_CALL`, "Function not found: <name>" |
| `allowedCallers` is `rendererOnly` (the default) | `INVALID_FUNCTION_CALL`, "cannot be called by agent (allowedCallers is rendererOnly)" |
| `requiresUserActivation`, none present | `INVALID_FUNCTION_CALL` |
| `args` fail the declared schema | `INVALID_FUNCTION_CALL`, "Invalid arguments ..." |
| catalog protocol version differs from the message's | `INVALID_FUNCTION_CALL` |
| evaluating `args` or the function fails | `EXECUTION_ERROR`, fixed text (call 5) |

Order: surface, catalog, function, caller, activation, argument evaluation, schema, run. `agentOnly`
and `rendererOrAgent` pass the caller check. `args` evaluate in the root scope of the surface, or
an isolated empty `{}` model without `surfaceId` (never another surface's data); `@index` fails
(`EXECUTION_ERROR`, message contains "index"). Nested calls of `args` resolve per 4a (own catalog,
else the surface default; none without a surface). An `args` entry that routes to the agent makes
the call wait: the `rendererFunctionResponse` is sent when it settles (an `RpcRun` in the pending
table, same machinery as an action). Activation: `handle_with_activation(msg, user_activation)`;
`handle` passes `false`. The response value `void` is `null`.

### Actions

`Action` is parsed from the protocol JSON (`{"event": {...}}` or `{"functionCall": {...}}`; the
v0.9 direct shorthand `{"name", "context"}` only where a `[versions]`-listed case needs it is
refused, call 8). `MessageProcessor::dispatch_action(surface_id, source_component_id, action,
scope: ActionScope, gesture: Gesture) -> Result<Outcome, Error>`:

- `ActionScope { base: Pointer, index: Option<usize> }` (the template item the component sits in),
  `Gesture { user_activation: bool, metadata: Option<Extensions> }`. `gesture(...)` is
  `dispatch_action` with `user_activation: true`; a programmatic invocation passes `false`.
- Unknown surface: `Err(SurfaceNotFound)`. A malformed action (no `name`, `userMessage` neither
  string nor null) is not an `Err`: it appends `INVALID_ACTION` to `Outcome.errors` and dispatches
  nothing. `metadata.extensions` keys must be UAX #31 identifiers, else `Err` (Validation) and
  nothing is dispatched (`ident` module).
- `event`: evaluate `userMessage`, then `context` entries **in declared order, one at a time**,
  each `Mode::Imperative`, each value resolved before the next entry is evaluated (a routed call
  in entry n delays entry n+1; failure of entry n stops the run, reports once, dispatches
  nothing). Resolved: `Outcome.outbound` gets `action { name, surfaceId, sourceComponentId,
  timestamp, context, userMessage?, metadata? }`. `null` `userMessage` is absent.
- `functionCall`: evaluated in `Mode::Imperative` with the gesture's activation. A local
  function's result is dropped; an agent function sends `callAgentFunction` and the run ends on
  its answer. A local failure appends `EXECUTION_ERROR` with the surface id, a routed failure
  `EXPRESSION_ERROR` with the call id; earlier steps' effects stay. Nothing is dispatched.
- Pipelines wait: a run that hit `Pending` is an `ActionRun` in the table, resumed by the
  settlement of the call it waits on. Resumption continues at the entry that waited; entries
  already resolved are kept in the run, so no entry (and no agent call) is evaluated twice.
- `@@` keys and `@index` follow 4a evaluation (`@@path` literal; `@index` uses `ActionScope`).

**Data writes by functions.** The suite's `incrementCounter` is a local function that changes
the data model. `CallContext::set_data(path, value) -> Result<(), Error>` records a write; it
works only in `Mode::Imperative` (a binding or check calling it gets `EXPRESSION_ERROR` "writes
are not allowed in a binding"). The processor applies recorded writes in order after the call (or
after each step, so a halting pipeline keeps the earlier ones) through the same bounded
`DataModel::set` as `updateDataModel` (`Write`s are returned in `Outcome` for Plan 5's `ChangeSet`
only as `// MVP: t-1689`).

### Time

`trait Clock { fn now_iso8601(&self) -> String; fn now_ms(&self) -> u64; }` in the runtime;
`MessageProcessor::new(catalogs, Arc<dyn Clock + Send + Sync>)`: the clock is required (owner,
2026-12-05), so no processor can dispatch an unstamped action. Plan 6's host implements it with `Date`.
Deadlines are `now_ms() + timeout`; the host schedules `expire`.

### What Plan 6 calls

| Plan 6 element | 4b API |
|---|---|
| `NodeCtx::fire(action)` | `processor.dispatch_action(surface, component, action, ActionScope, Gesture::default().active())` inside the click handler |
| `processor.gesture` | `MessageProcessor::gesture(...)`: user activation true; `openUrl` really opens. Extensions: `Gesture::with_extensions(map)`, keys UAX #31 identifiers |
| `A2uiHost::handle(msg)` | `handle(&msg)`, then `on_outbound(outcome.outbound)`, report `outcome.errors` as `RendererMessage::error`, signals from `settled` |
| `A2uiHost` timer | `set_timeout` calling `expire()` (the clock supplies now) at `next_deadline_ms()`; a timed out binding call is not cached, so the host backs off before it evaluates the binding again |
| a binding that waits | `evaluate_reactive(surface, value, Pass)` returns `Resolved.pending`; re-evaluate with `Pass::Again` when a `Settled` arrives |
| a host call to the agent | `call_agent(surface, id, &call, timeout_ms)`; an id in flight is `Err` (`is_duplicate_call_id`), never a settlement of the live call |

`RendererMessage::to_json` is the wire form `on_outbound` serializes. 4b adds none of this to the
runtime's dependencies.

## Conformance

- `dispatch_action` (18 cases). The harness registers test functions `incrementCounter` (writes
  `path += step`), `failingAction` (always fails) and `openUrl` (basic catalog, stubbed opener).
  `expectDispatched` compares the one `action` message in `outbound` (`timestampIso8601`: format
  only); `null`: none. `expectDataModel` reads the surface model. `expectError` maps to
  `Outcome.errors` (`code`, `surfaceId`, `message` substring) or to `Err` (`category`).
- `handle_rpc` (33 cases): `message` cases through `handle_with_activation`; `outboundCall`
  cases through `call_agent`, `inboundResponse` through `handle`, `afterCall` through
  `cancel_surface_calls` / `dispose`, `timeoutMs` through a test `Clock` and `expire`;
  `outboundListener: false` through `with_agent_routing(false)`. `uiBindingScenario` (3 cases)
  and the `uiActionFallbackScenario` with `localFunctions.effect.setData` need components or a
  declarative function: the first three become `[cases]` skips naming t-1689; the action
  scenarios run (their local functions are registered by the harness with `set_data`).
  `functionMetadata` builds the case's catalog (`allowedCallers`, `requiresUserActivation`,
  `parameters`) and a registered echo implementation (`playMedia` returns `{playing: true,
  timestamp: 0}` etc.: the harness table is part of the plan).
- `route_agent_function` (43 cases): build catalogs (`localFunctions` from the basic catalog,
  `agentFunctions` schema-only with their `args` schema), processor with routing on, surface
  `main`; `evaluate` steps `as: binding` use `evaluate_routed(Reactive)`, `check` the same with
  the pass rule (pending passes), `action` and `event` use `dispatch_action` with activation;
  `respond` calls `handle(agentFunctionResponse)` for the `call`-th outbound call;
  `updateData`, `cancelSurfaceCalls`, `deleteSurface` map to their processor method.
  `expectValues` re-evaluates every earlier binding after each step (this is the stand-in for
  Plan 5's reactivity: harness-only). Cases needing `checks` on components or a v0.9 surface:
  `[cases]` skips with t-1689 or `[versions]`.
- The three `[actions]` skips (`dispatch_action`, `handle_rpc`, `route_agent_function`) are
  removed; `skips_tests.rs` (`explained` list) already allows `t-1689` and `t-1710`.

## Calls made (the planner's, open to the owner's correction)

1. **Router as a trait object, not channels.** The evaluator stays synchronous and pure given a
   `Router`; no `Future`, no callback closure. Rejected: callbacks stored in the registry
   (reintroduces `Arc<Mutex>`), re-running whole evaluations on settle inside the runtime (that
   is Plan 5's job, driven by `Settled`).
2. **Two outcomes lists beyond `outbound`.** `settled` and `errors` are additions to the ticket's
   `Outcome.outbound`. Without them the harness cannot read a correlated result or the surface
   error channel, and Plan 5/6 would need a second callback.
3. **Counter call ids.** `"a2ui-<n>"` is deterministic and satisfies "results free of randomness"
   but is unique only per processor lifetime. A host reconnecting a webxdc session to one agent
   sets a prefix.
4. **Injected clock, host-driven expiry.** (Owner, 2026-12-05: the `Clock` is a required argument of
   `MessageProcessor::new`.) No timer in the runtime; `expire(now_ms)` plus
   `next_deadline()`. Default timeout: none (a call without `timeoutMs` waits until answered,
   cancelled or disposed), because the protocol sets no default and the suite says "no timers".
   A host can set `with_default_timeout`.
5. **Fixed `EXECUTION_ERROR` text.** A failing renderer function answers "An error occurred
   during function execution." plus the function name, never the internal message: an
   implementation's message may quote data the agent should not read back. The exception is the
   `@index` message, which names no data. The detail goes to `Outcome.errors` of the host.
6. **Schema defaults.** `FunctionDef::validate_args` applies `default`s of top-level `properties`
   only (the case `schema_only_function_sends_parsed_arguments` needs no more); nested defaults are
   a documented limit.
7. **`INVALID_ACTION`.** Absent from the protocol text, present in three suite cases; added as
   an `ErrorCode` because `renderer_to_agent.json` accepts any non-validation code string.
8. **No v0.9 shorthand in the runtime.** The v0.9 `{name, context}` action form
   (`test_action_direct_name_shorthand`) is read as the v1.0 `event` body only when the case runs
   in the harness's versionless adapter; the runtime parses v1.0 shapes. That case, versionless,
   is already covered by the `[versions]` skip.

## Amendment

The plan's "Amendments (2026-12-05, docs review)" section overrides this design where they differ
(names, dependency direction, harness catalogs, counts).

## Left to the plan

Exact module split (`rpc/{mod,key,pending,run}.rs`, `action/{mod,parse,run}.rs`,
`processor/{rpc,actions}.rs`), error variant names and messages, test lists, the sub-task list in
Oku, and the three suites' case-by-case skip table (the plan lists it from the YAML).
