# a2ui-conformance

Runs `vendor/a2ui/conformance/core/*.yaml` against `a2ui-runtime`, one libtest-mimic trial per case
(`tests/core.rs`). Not published. `tests/versionless_functions.rs` replays `functions.yaml`'s
versionless `evaluate_function` cases on v1.0; `versionless.toml` `[[wrap]]` pins `{key: expect}`.

## Modules
- `case`: `Case` (suite, name, action, body), `parse_suite`, `load_suite`; `effective_version` classifies the version, first match wins:
  top-level or `catalog.protocolVersion`, first message's `version`, `args.version`, first catalog (`catalogs`, `catalogPaths`,
  `catalogPath`, inline `catalog`; none declared = `0.9`), a v0.8 envelope key, suite suffix `_v1_0`; no leading `v`. A version-dependent
  action left unclassified is `VersionError::Unclassified`, a read or type error `VersionError::Failed`. `Skips::reason_for` skips an
  unclassified case named in `[cases]`/`[actions]`, fails every other error; `at()` is `suite#name`.
- `skips`: `skips.toml` `[actions]`, `[cases]`, `[versions]` (each with a reason; the version-neutral `data_model`, `resolve_path`,
  `parse_expression_template` ignore `[versions]`). An entry matching no case fails `skips_toml_entries_all_match_a_case`. `keys`: strict
  key checks; an unread key fails the case.
- `compare`: `json_eq`, `schema_eq` (`enum`/`required` as multisets), `expect_error`: a string matches the message only; a mapping takes
  `category` (`ValidationError` also accepts `IntegrityError`/`RecursionError`), `message` (case-insensitive literal, then regex), `code`,
  `path`, `surfaceId`, `functionCallId`, `details` (by index: `path`, `code`, `surfaceId`), `rendererError`; any other key fails.
- `outbound`: `validate_renderer_message` and `check_renderer_error` check against upstream's `renderer_to_agent.json`. `manifest`:
  upstream's executed-case JSONL, aliased ids in `rust-core-<pid>.aliased.txt`, when `A2UI_CONFORMANCE_MANIFEST_DIR` is set. `paths`:
  `upstream_root`, `read_json`, `expect_file`.
- `handlers`: `handler(action)`, one runner per implemented action: schema_doc, common_type, round_trip, from_json, to_json, derive,
  validation_schema (`schema_eq`), catalog_checks (entries, `selfContained`, `matchesBuiltinCatalog`); `catalog_input`
  (`catalogId`/`protocolVersion` overrides); `processing` (`process_messages` reads components as sent, `validate` on a
  node-building processor);
  `snapshot`: the resolved components and validation by instance id, and `dropped` (reachable from `root` by raw child ids, no node: `View::Resolved` fails; orphans and template ids excused); `catalogs`; `surfaces`; `reports`; `functions`
  (`evaluate_function`, `select_catalog`); `harness`: the shared builder (`declare`, `catalog`, `processor`) of `actions`, `rpc`, `routing`;
  `actions`: `dispatch_action` with `incrementCounter`/`failingAction`; `rpc`: `handle_rpc`, one runner per scenario (`inbound`, `calls`,
  `action`, `binding`: `uiBindingScenario` on a node-resolving surface), `echo` the function table;
  `routing`: `route_agent_function`, per-case catalogs and surface `main`; each step runs `Pass::First`, then every binding and check again with `Pass::Again`.
  `growth`: `measure_growth` (`process_messages` at n and 4n: warmup, 5 alternating runs, medians); a normal run records it
  skipped (`skip_reason`), `just perf` (`A2UI_RUN_TIMING=1`, release) runs it.
  `nodes`: `resolve_nodes` (fixture, ops incl. `invoke`, per-step assertions by node address; `dispatch`: `events` and `functions` (`openUrl` only)); `upgrade` rewrites a v0.9.1 case to v1.0 for the
  derived copies `nodes_upgrade.toml` lists (`upgrades`), which `tests/core.rs` runs as `<case>::upgraded`;
  a copy's `task` and its `skips.toml` entry must agree (later than 7: skipped; 7: runs).

Depends on: `a2ui-runtime`, `a2ui-catalog-basic`, `jsonschema`, `percent-encoding`.

## Rule
A failing case is fixed in `a2ui-runtime`, never by bending the harness.

Accepted advisory: RUSTSEC-2024-0449 (`unsafe-libyaml` unmaintained, via `serde_yaml_ng`), a warning
only: this harness parses vendored YAML, never reaching `a2ui-runtime`. No audit ignore entry.
