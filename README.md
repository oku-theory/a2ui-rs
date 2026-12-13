# a2ui-rs

Rust implementation of the renderer side of [A2UI](https://github.com/a2ui-project/a2ui) v1.0,
checked against the upstream conformance suites, with a Leptos renderer.

| Crate | Role |
|---|---|
| `a2ui-runtime` | Protocol state: data model, expressions, surfaces, catalogs, actions, calls to the agent (pure Rust) |
| `a2ui-catalog-basic` | The published v1.0 basic catalog, loaded with `a2ui-runtime` |
| `a2ui-leptos` | Leptos renderer of the basic catalog in the browser (`wasm32`, CSR), accessible, with a media URL policy |
| `a2ui-conformance` | Runs the vendored upstream suites (not published) |
| `fuzz/` (`a2ui-fuzz`) | libFuzzer targets and oracles in their own workspace: `just fuzz <target>` |

`vendor/a2ui` is a copy of upstream files (Apache-2.0) at the commit in `vendor/UPSTREAM`;
refresh it with `just vendor-sync <commit>`.

## Status

Conformance: stages C1 (data model, paths, expression parsing), C2 (catalogs, common types,
agent-to-renderer schema) and C3 (message processing, validation, renderer reports) pass;
the `route_agent_function` suite (calls to the agent, actions, reactive resolution) and node
resolution pass; the framework adapter and accessibility suites run in `a2ui-leptos`'s browser
tests (20 of 22 and 6 of 6 cases). The remaining skips, each with its reason, are listed in
crates/a2ui-conformance/skips.toml and crates/a2ui-leptos/tests/support/skips.toml.

Licensed under MIT or Apache-2.0, at your option, except `a2ui-catalog-basic`, which is
Apache-2.0 only, as the upstream catalog it embeds.
