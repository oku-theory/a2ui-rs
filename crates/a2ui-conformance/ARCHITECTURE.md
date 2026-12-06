# a2ui-conformance

Runs `vendor/a2ui/conformance/core/*.yaml` against `a2ui-runtime`, one libtest-mimic trial per case
(`tests/core.rs`). Not published. `tests/versionless_functions.rs` replays `functions.yaml`'s
versionless `evaluate_function` cases on v1.0; `versionless.toml` `[[wrap]]` pins `{key: expect}`.

## Modules
- `case`: `Case` (suite, name, action, body), `parse_suite`, `load_suite`; `effective_version`
  classifies the version, first match wins: top-level or `catalog.protocolVersion`, first
  message's `version` (`messages`, `payload`, first step), `args.version`, first catalog
  (`catalogs`, `catalogPaths`, `catalogPath` file or inline `catalog`, or none in an
  `evaluate_function`; none declared = `0.9`), a v0.8 envelope key, suite suffix `_v1_0`; no
  leading `v`. A version-dependent action left unclassified is `VersionError::Unclassified`, only
  the version-neutral ones give `None`; a read or type error is `VersionError::Failed`.
  `Skips::reason_for` skips an unclassified case named in `[cases]`/`[actions]`, fails every
  other error; `at()` is `suite#name`.
- `skips`: `skips.toml` `[actions]`, `[cases]`, `[versions]` (each with a reason; the
  version-neutral `data_model`, `resolve_path`, `parse_expression_template` ignore `[versions]`).
  An entry matching no case fails `skips_toml_entries_all_match_a_case`.
- `keys`: strict key checks; an unread key fails the case.
- `compare`: `json_eq`, `schema_eq` (`enum`/`required` as multisets), `expect_error`: a string
  matches the message only; a mapping takes `category` (`ValidationError` also accepts
  `IntegrityError`/`RecursionError`), `message` (case-insensitive literal, then regex), `code`,
  `path`, `surfaceId`, `functionCallId`, `details` (by index: `path`, `code`, `surfaceId`),
  `rendererError`; any other key fails.
- `outbound`: `validate_renderer_message` checks a message against upstream's
  `renderer_to_agent.json` (stand-in `catalog.json`); `check_renderer_error` does so for errors.
- `manifest`: upstream's executed-case JSONL, aliased ids per case in `rust-core-<pid>.aliased.txt`
  (outside the comparer's `*.jsonl` glob), when `A2UI_CONFORMANCE_MANIFEST_DIR` is set.
- `paths`: `upstream_root` (the vendored `vendor/a2ui`), `read_json`, `expect_file`.
- `handlers`: `handler(action)`, one runner per implemented action: schema_doc, common_type,
  round_trip, from_json, to_json, derive, validation_schema (`schema_eq`), catalog_checks
  (entries, `selfContained`, `matchesBuiltinCatalog`); `catalog_input` (inline or `catalogPath`,
  `catalogId`/`protocolVersion` overrides); `processing` (`process_messages`, `validate`);
  `catalogs` (v1.0 catalogs, stubs opened, missing ids aliased); `surfaces`; `reports`;
  `functions` (`evaluate_function`, `select_catalog`); `harness`: the shared builder (`declare`,
  `catalog`, `processor`) of `actions`, `rpc` and `routing`; `actions`: `dispatch_action`
  with `incrementCounter`/`failingAction`; `rpc`: `handle_rpc`, one runner per scenario
  (`inbound` messages, `calls` outbound calls with timeout/cancel/dispose, `action` UI
  fallback), `echo` the function table. `uiBindingScenario` is skipped (t-1689);
  `routing`: `route_agent_function`, per-case catalogs and surface `main`; each step runs
  `Pass::First`, then every binding and check again with `Pass::Again`.

Depends on: `a2ui-runtime`, `a2ui-catalog-basic`, `jsonschema`, `percent-encoding`.

## Rule
A failing case is fixed in `a2ui-runtime`, never by bending the harness.

Accepted advisory: RUSTSEC-2024-0449 (`unsafe-libyaml` unmaintained, via `serde_yaml_ng`), a warning
only: this harness parses vendored YAML, never reaching `a2ui-runtime`. No audit ignore entry.
