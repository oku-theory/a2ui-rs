# a2ui-runtime

Renderer-side A2UI v1.0 runtime: state and evaluation; no rendering, I/O or async; wasm32-ready.

## Modules
- `error`: opaque `Error` (Snafu `Inner`, backtrace per variant; `process`, `evaluate`: boxed
  failures), `Error::function`, `category()`, `code()`, boxed context (`detail`: `path`, ids,
  `message_index`, `Detail` list, each stamped with the surface id); stable English.
- `quoted`: `Quoted` input, escaped, capped; `reason!` joins fixed text and `Quoted` only.
- `pointer`: the one RFC 6901 token codec (`escape_token`, `unescape_token`); `Pointer`: absolute,
  no empty segment, no `__proto__`/`constructor`/`prototype`, canonical indices up to 10 000.
- `data`: `DataModel`, one JSON document per surface; stored `null` reads as absent and `set` of
  `null` deletes. `set` creates missing containers, validating the whole path first; each change
  returns a `Write` (path, previous value) whose `changes(watched)` compares values;
  `set_undoable`/`undo` restore the first changed slot exactly (created containers, list length).
- `subscribe`: `Watchers<K>`; `notified(write, model)` lists the keys of observers whose pointer
  value changed (exact path, ancestors, descendants). `context`: `resolve_path(path, scope)`.
- `expression`: `parse_template` turns `${…}` templates into `Expr` parts (literal, path, call
  with named arguments); `\${` is literal; limits 10 000 characters, 1 000 parts, nesting 100.
- `schema`: embedded v1.0 `common_types`, `agent_to_renderer`; `validate_common_type` (cached).
- `function`: `FunctionRegistry`, `CallContext` (`interpolate`, ≤ 1 MiB); `coerce`. `evaluate`:
  `Evaluator`, `Scope` (failure `null` + 1 error; depth 100; `budget`: 10 000 steps), `select_*`.
- `regex`: `DialectRegex`: nom `parse` (heap stack), `safety`, `compile` (≤ 4096), backward `vm`.
- `rpc`: `CallFailure`. `keys`, `ident` (UAX #31). `validator`: `jsonschema` 2020-12, offline, maps a
  violation to a message, `DetailCode`, pointer. `catalog`: `Catalog`, `CatalogSet` (own ARCHITECTURE.md).
- `bundle`, `walk`, `ref_pointer`, `target`, `position`, `check`: `$ref` bundling, walking, v1.0
  `$ref` rules (self, `catalog.json`, `common_types.json`; no anchor or inner `$id`).
- `limits`: caps on agent JSON (64 levels, 128 KiB per pattern, nodes, calls, 256-byte keys, 4 KiB
  `$ref`s), node weight (64 bytes of text a node); `expand` follows `$ref`s, rejects cycles, depth.
- `message`: `AgentMessage::parse`/`from_json` check `MessageLimits` (1 MiB; text by `len`, values
  by escape-free estimate), then `envelope` (object, one action, "1.0"), `values` (`check_depth`:
  components, `dataModel`, `value`, call `args`, 50 containers), `schema` (action's branch,
  components opaque; first violation one `Detail`; surface faults carry the id or `""`;
  `callRendererFunction`: `INVALID_FUNCTION_CALL`), `typed` (by hand), `check_bindings` (`@call`
  chains up to 5, `@path` parses). `batch`: array, `{"messages": […]}`. A response holds a value xor an error: checked at read.
  `RendererMessage`: `error`, `action`, `call_agent_function`, `renderer_function_response`.
- `surface`: `Surface` (id, catalog id, `sendDataModel`, metadata, `DataModel`, components in
  arrival order, replaced in place; `unescaped_component`); `merged`: the view `commit` leaves.
- `processor`: `MessageProcessor` applies messages; a refused one changes nothing. `components`:
  counts, duplicate ids, per component size, id, catalog (`resolve`), `@@` collisions,
  `validate_located` (`/components/<i>`); `children`: edges via catalog child slots. Pre-commit
  (merged view): `topology` (self-reference, dangling, Kahn cycle, missing root, unreachable, depth
  > 50), `composition` (`allowedParents`/`allowedChildren` of reachable edges with an end in the
  message or newly reached; `root` under `Surface`). `ValidationRules` (strict default),
  `StateLimits`; `handle_batch` stamps `message_index`; non-object data root refused; `Outcome`
  (`outbound`, `settled`, `errors`; `merge`; an `Err` drops it); `evaluate`; `reports`.

## Dependencies
`snafu`, `serde_json`, `unicode-ident`, `percent-encoding`, `nom` (`alloc` only), `jsonschema`
(default features off; `wasm-bindgen` via `getrandom` on wasm32, checked by `just deps`).
