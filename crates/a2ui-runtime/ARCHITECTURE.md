# a2ui-runtime

Renderer-side A2UI v1.0 runtime: state and evaluation; no rendering, I/O or async; wasm32-ready.

## Modules
- `error`: opaque `Error` (Snafu `Inner`; `process`, `evaluate`, `function`: boxed failures),
  `category()`, `code()`, boxed context (`detail`: `path`, ids, `message_index`, `Detail` list).
- `quoted`: `Quoted` input, escaped, capped; `reason!` joins it to fixed text. `pointer`: the one
  RFC 6901 token codec (`escape_token`, `unescape_token`); `Pointer`: absolute, no empty segment, no `__proto__`/`constructor`/`prototype`, canonical indices up to 10 000.
- `data`: `DataModel`, one JSON document per surface; stored `null` reads as absent and `set` of
  `null` deletes. `set` creates missing containers, validating the whole path first; each change
  returns a `Write` (path, previous value) whose `changes(watched)` compares values;
  `set_undoable`/`undo` restore the first changed slot exactly (created containers, list length).
- `subscribe`: `Watchers<K>`; `notified(write, model)` lists observers whose value changed (path,
  ancestors, descendants). `context`: `resolve_path(path, scope)`.
- `expression`: `parse_template`: `${…}` into `Expr` parts (literal, path, call); `\${` is literal;
  limits 10 000 characters, 1 000 parts, nesting 100.
- `schema`: embedded v1.0 `common_types`, `agent_to_renderer`; `validate_common_type` (cached).
- `function`: `FunctionRegistry`, `CallContext` (`interpolate`, `set_data`); `coerce`. `evaluate`:
  `evaluate_routed`, `call_function`, `Scope`, `Router`/`Mode`/`Routed`; `call_route`.
- `regex`: `DialectRegex` (`parse`, `safety`, `compile` ≤ 4096, backward `vm`). `rpc`: `CallFailure`,
  `CallKey`, `PendingCalls`. `clock`: `Clock`, `FixedClock`. `keys`, `ident`. `validator`:
  `jsonschema` 2020-12. `catalog`: own doc. `bundle`, `walk`, `ref_pointer`, `target`,
  `position`, `check`: `$ref` bundling, v1.0 rules. `limits`: caps on agent JSON (64 levels,
  128 KiB per pattern, nodes, calls, 256-byte keys, 4 KiB `$ref`s), node weight; `expand`: `$ref`s.
- `message`: `AgentMessage::parse`/`from_json` check `MessageLimits` (1 MiB; text by `len`, values
  by escape-free estimate), then `envelope` (object, one action, "1.0"), `values` (`check_depth`:
  components, `dataModel`, `value`, call `args`, 50 containers), `schema` (action's branch,
  components opaque; first violation one `Detail`; surface faults carry the id or `""`;
  `callRendererFunction`: `INVALID_FUNCTION_CALL`), `typed` (by hand), `check_bindings` (`@call`
  chains up to 5, `@path` parses). `batch`: array, `{"messages": […]}`. A response holds a value xor an error: checked at read.
  `RendererMessage`: `error`, `action`, `call_agent_function`, `renderer_function_response`.
- `action`: `Action::parse` (event or function call), `ActionScope`, `Gesture`; `run`: `ActionRun`
  (one step per `userMessage` or `context` entry) and `Replay`, the router matching a step's asks.
- `surface`: `Surface` (id, catalog id, `sendDataModel`, metadata, `DataModel`, components in
  arrival order, replaced in place; `unescaped_component`); `merged`: the view `commit` leaves.
- `processor`: `MessageProcessor` applies messages; a refused one changes nothing. `components`:
  counts, duplicate ids, per component size, id, catalog (`resolve`), `@@` collisions,
  `validate_located`; `children`: edges via catalog child slots. Pre-commit (merged view):
  `topology` (self-reference, dangling, Kahn cycle, missing root, unreachable, depth > 50),
  `composition` (`allowedParents`/`allowedChildren` of reachable edges with an end in the message
  or newly reached; `root` under `Surface`). `ValidationRules` (strict), `StateLimits`;
  `handle_batch` stamps `message_index`; `Outcome` (`outbound`, `settled`, `errors`; `merge`);
  `evaluate`; `reports`. `rpc`: inbound `callRendererFunction` (routed args park a `Run`);
  `settle`: `call_agent`, responses, `expire`, `cancel_surface_calls`, `dispose`; `actions`:
  `dispatch_action`, `gesture`; `reactive`: `evaluate_reactive(surface, value, Pass)`: a binding
  shares and caches calls; `Pass::First` resends a failed one, `Pass::Again` keeps it.
## Dependencies
`snafu`, `serde_json` (`preserve_order`), `unicode-ident`, `percent-encoding`, `nom` (`alloc`
only), `jsonschema` (default features off; `wasm-bindgen` via `getrandom` on wasm32, checked by `just deps`).
