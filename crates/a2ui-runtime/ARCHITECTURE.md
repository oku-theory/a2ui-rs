# a2ui-runtime

Renderer-side A2UI v1.0 runtime: state and evaluation; no rendering, I/O or async; wasm32-ready.

## Modules
- `error`: opaque `Error` (Snafu `Inner`; `process`, `evaluate`, `function`: boxed failures), `category()`, `code()`, boxed context
  (`detail`: `path`, ids, `message_index`, `Detail` list).
- `quoted`: `Quoted` input, escaped, capped; `reason!` joins it to fixed text. `pointer`: the one RFC 6901 token codec; `Pointer`: absolute,
  no empty segment, no `__proto__`/`constructor`/`prototype`, canonical indices up to 10 000.
- `data`: `DataModel`, one JSON document per surface; stored `null` reads as absent and `set` of `null` deletes. `set` creates missing
  containers, validating the whole path first; each change returns a `Write` (path, previous value) whose `changes(watched)` compares
  values; `set_undoable`/`undo` restore the first changed slot exactly (created containers, list length).
- `subscribe`: `Watchers<K>` (pointer-ordered index; `unwatch(key)`); `notified(write, model)` lists observers whose value changed (path, ancestors, descendants), in registration order. `context`:
  `resolve_path`. `expression`: `parse_template` (`${…}` into `Expr` parts; `\${` is literal; 10 000 characters, 1 000 parts, nesting 100).
  `schema`: embedded v1.0 `common_types`, `agent_to_renderer`. `function`: `FunctionRegistry`, `CallContext`, `coerce`. `evaluate`:
  `evaluate_routed` (`Evaluation.reads`: paths read, `calls`: `CallKey`s asked), `call_function`, `Scope`, `Router`/`Mode`/`Routed`; `call_route`.
- `regex`: `DialectRegex` (`compile` ≤ 4096, backward `vm`). `rpc`: `CallFailure`, `CallKey`, `PendingCalls`. `clock`: `Clock`,
  `FixedClock`. `keys`, `ident`. `validator`: `jsonschema` 2020-12. `catalog`: own doc. `bundle`, `walk`, `ref_pointer`, `target`,
  `position`, `check`: `$ref` bundling, v1.0 rules. `limits`: caps on agent JSON (64 levels, 128 KiB per pattern, 256-byte keys, 4 KiB
  `$ref`s), node weight; `expand`: `$ref`s.
- `message`: `AgentMessage::parse`/`from_json` check `MessageLimits` (1 MiB), then `envelope` (object, one action, "1.0"), `values`
  (`check_depth`: 50 containers), `schema` (action's branch, components opaque; first violation one `Detail`; surface faults carry the id or
  `""`; `callRendererFunction`: `INVALID_FUNCTION_CALL`), `typed` (by hand), `check_bindings` (`@call` chains up to 5, `@path` parses).
  `batch`: array, `{"messages": […]}`. A response holds a value xor an error. `RendererMessage`: `error`, `action`, `call_agent_function`,
  `renderer_function_response`.
- `action`: `Action::parse`, `ActionScope`, `Gesture`; `run`: `ActionRun` (one step per `userMessage` or `context` entry) and `Replay`.
  `surface`: `Surface` (id, catalog id, `sendDataModel`, metadata, `DataModel`, components by arrival sequence, replaced in place, a
  removed one's sequence released); `view`: `View`, the surface `commit` leaves, read without storing; `graph`: `Graph` (children,
  parents keyed by id, depth below `root`, ordered dangling and unreachable sets; `stage` seeds from the edge-set diff and relaxes
  the closure of the seeds, building a `GraphDelta`; `commit` applies it; the whole-surface checks live on as the `oracle` the
  seeded differential test holds it to).
- `processor`: `MessageProcessor` applies messages; a refused one changes nothing. `components`: counts, duplicate ids, size,
  catalog (`resolve`), `@@` collisions, `validate_located`; `children`: a component's edges via catalog child slots. Pre-commit
  (`View` and `GraphDelta`): `topology` (reads each sent component's edges, words the `Graph` faults: self-reference, dangling,
  cycle, missing root, unreachable, depth > 50), `composition` (`allowedParents`/`allowedChildren` of reachable edges with an end
  in the message or newly reached). `ValidationRules` (strict), `StateLimits`; `handle_batch` stamps `message_index`; `Outcome`
  (`outbound`, `settled`, `errors`; `merge`); `rpc`: inbound `callRendererFunction` (routed args park a `Run`); `settle`:
  `call_agent`, responses (an answer refreshes the nodes holding its call key with `Pass::Again`; a
  timeout, cancellation or disposal refreshes none), `expire`, `dispose`; `actions`: `dispatch_action`,
  `gesture`, `invoke`/`invoke_with` (a node's action; user activation is a flag), calling `rpc` back (`wake_runs`,
  `wake_actions`), one cap `check_room`; `reactive`: `evaluate_reactive(.., Pass)` = `evaluate_scoped(.., ScopeSpec::root(), Pass)`;
  `nodes`: with `with_nodes(true)`, a message computes a `Delta` (a fresh build is a refresh from an empty tree) before committing, and a refusal past `max_nodes` leaves everything untouched; `Recorder` records wanted calls, sent at commit.
  `changes`: `ChangeSet` (nodes created, updated and destroyed, data paths, surfaces), queued by every message and drained into `Outcome.changes` when a call returns `Ok` (a failed batch leaves its earlier changes queued for `take_changes`); `dispose_surface` destroys a surface's tree. `remove`: `remove_component` stages a removal through `topology` and `composition` under the processor's rules, then refreshes.
- `node`: `Node` (`NodeId`, component and instance ids, `NodeState`, `Accessibility` (the `accessibility` envelope key, validated beside `metadata`, read in the node's scope: `Builder::accessibility` watches its paths and calls; a change sets `Updated.accessibility`, never a name in `props`; a `hidden` that is pending or failed reads `None`, not hidden: fail-open), `Prop`s: `Binding` carries the value and a write path, `Validation`, from `Builder::checks`: the failed checks, the rule's message over the result's own; `None` without checks),
  `NodeTree` (nodes, reads and calls by node; `watcher_count`), `refresh` (walks `PropSpec`s, re-reading only dirty nodes, matching children by component, path and occurrence), `template` (a `{componentId, path}` children list: one item per array element, ids suffixed `_i`, outer index first; `@index` reads the last; the parent watches the array's shape, not its items), `delta` (`Delta`, `Updated`: what a refresh decided, committed by `NodeTree`).
## Dependencies
`snafu`, `serde_json` (`preserve_order`), `unicode-ident`, `percent-encoding`, `nom` (`alloc` only), `jsonschema` (default features off; `wasm-bindgen` via `getrandom` on wasm32, checked by `just deps`).
