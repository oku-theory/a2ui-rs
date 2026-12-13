# ADR: the a2ui-leptos renderer (Plan 6, decisions 131 to 150)

Status: accepted, implemented on branch `2027-feat/a2ui-leptos` (t-2027). Date: 2026-12-13.
Design: `docs/specs/2026-12-07-a2ui-rs-plan-6-design.md`; plan:
`docs/plans/2026-12-07-a2ui-rs-plan-6-leptos.md`. It supersedes the `a2ui-leptos` parts of
`docs/specs/2026-11-10-a2ui-rs-leptos-design.md`.

## Context

Plans 1 to 5 built a renderer-side runtime that resolves a surface into a tree of `Node`s and
reports what changed as a `ChangeSet`, with no I/O, callbacks or async. A browser renderer had to
turn that tree into accessible DOM, feed user input back, drive the runtime's call deadlines, and
keep agent-controlled strings from ever becoming markup.

## Decisions

Reactivity and host

- 131 One `RwSignal` per `NodeId`, written from the `ChangeSet`; no `Trigger` per path.
- 132 Renderers read resolved `Prop`s only, never the data model or a path.
- 139 Calls queue while one runs; `on_outbound` runs after the processor borrow is released; the
  host never calls the processor from inside `apply_changes`.
- 140 Every `Outcome` is consumed whole: `changes`, then `outbound`, `errors`, `settled`.
- 141 One rescheduled `set_timeout` with a clamp, a minimum `expire` interval
  (`MIN_EXPIRE_INTERVAL_MS`) and `visibilitychange` handling.
- 142 `BrowserClock` is monotonic: `performance.timeOrigin + now()`.
- 147 `RendererRegistry` is public API; a second catalog's types register the same way.

Build and dependencies

- 133 CSR only: Leptos `csr`, default features off, no `ssr`, no `hydrate`.
- 134 Leptos pinned exactly (`=0.8.23`); a bump is a reviewed task.
- 148 Runtime changes ship first, as their own release; the renderer depends on the released one.
- 150 `MIT OR Apache-2.0`, versioned with the workspace by release-plz.

Runtime boundary

- 135 Runtime gaps (`accessibility`, programmatic gesture) are fixed in `a2ui-runtime`, never
  worked around in the renderer. The cyclic gap does not exist: Decision 120 stands.

Safety and accessibility

- 138 Content safety: text nodes only, closed element, attribute and class sets, a scheme
  allowlist for media URLs (`UrlPolicy`, narrowable, never widened), a closed Icon table, a
  source scan against `inner_html`, a browser test per sink.
- 136 A Rust checker stands in for axe-core for the four rules the suite names; it is
  mutation-verified, and an unknown rule id in the YAML fails the drift gate.
- 137 Accessibility ships with each component; the checker landed before the components.
- 144 Label precedence, hidden handling (`hidden`, `inert`, `aria-hidden`), the Tabs keyboard
  model, native `dialog`, `aria-disabled` for blocked actions, live regions present before their
  content, generated ids.
- 145 Current evergreen Chrome, Firefox and Safari; no polyfill. The suite runs in headless Chrome.

Testing

- 143 Three layers (native nextest, browser `wasm_bindgen_test`, conformance); `just browser-test`
  is in `just ci`, with a pinned driver, a runner-version check and an executed-count check; no
  `#[ignore]`.
- 146 The browser suites own a per-case skip list with a drift gate; `a2ui-conformance`'s
  `skips.toml` actions point at it.
- 149 No gallery: the full-surface conformance test is the end-to-end smoke.

## Consequences

- Of the 22 adapter cases 20 run, and 6 of 6 accessibility cases. Case 11 (a v1.0 theme change,
  a runtime feature) and case 12 (cycles, Decision 71) stay skipped with their reasons.
- The empty mount is 32 320 B gzipped against a 40 000 B budget that `just wasm-size` enforces.
- Contrast, landmarks, heading and focus order are not machine-checked; the crate README says so.
- Leptos brings licenses the workspace did not have; they are admitted per crate (below).

## Dependency review (re-measured 2026-12-13, against T5's numbers)

| Measure | T5 (`18aee2c`) | Now |
|---|---|---|
| Packages in `Cargo.lock` | 283 | 283 |
| Workspace packages for `wasm32` | 261 | 264 |
| `a2ui-leptos` normal tree on `wasm32` (now: `cargo tree -e normal,no-proc-macro`) | 170 | 169 |
| Empty mount, release, after wasm-bindgen: wasm / gzip | 124 066 / 32 350 B | 124 762 / 32 320 B |
| JS glue | 23 114 B | 23 114 B |

Direct dependencies: `a2ui-runtime`, `a2ui-catalog-basic`, `leptos` (`=0.8.23`), `serde_json`,
`snafu`, and on `wasm32` `js-sys` and `web-sys` at the release `wasm-bindgen` locks (the clock,
timer, window and form controls Leptos's own features do not cover). At T5 the crate had `leptos`
alone; every normal dependency added since is a workspace crate or was already in the tree
through Leptos (`serde_json`, `js-sys`, `web-sys`; `snafu` through the runtime). Dev dependencies
added: `a2ui-conformance`, `rstest`, and on `wasm32` `wasm-bindgen-futures` and `web-sys`.

`cargo deny check licenses sources` passes with two per-crate exceptions: `xxhash-rust`
(BSL-1.0, through `server_fn`) and `base16` (CC0-1.0, through `wasm_split_macros`).
`cargo audit --deny yanked` passes with two allowed warnings: `paste` (RUSTSEC-2024-0436,
unmaintained, through `either_of` and `tachys`) and `unsafe-libyaml` (RUSTSEC-2024-0449, through
`serde_yaml_ng` in the unpublished conformance harness, present before Plan 6). `thiserror` arrives through
Leptos only, as the design accepts.
