# a2ui-leptos

The Leptos renderer for A2UI v1.0 surfaces (Plan 6): it renders the node tree an
`a2ui-runtime` `MessageProcessor` resolves, in the browser, with Leptos `=0.8.23` in client-side
rendering (`csr`, `default-features = false`). The design is
`docs/specs/2026-12-07-a2ui-rs-plan-6-design.md`; the plan is
`docs/plans/2026-12-07-a2ui-rs-plan-6-leptos.md`.

- `src/lib.rs`: the crate root and its documentation.
- `src/host.rs`, `src/host_builder.rs`: `Host`, one processor in a `StoredValue`; every call
  queues an op (`src/queue.rs`, decision 139) and the outermost drains it, routing each
  `Outcome` whole (changes in one batch, then outbound, errors, settled). One timer
  (`src/timer.rs`) follows `next_deadline_ms`, spaced by `src/schedule.rs`; `visibilitychange`
  also runs `expire`. Dropping the host clears the timer and disposes the processor.
- `src/table.rs`, `src/view.rs`: one `RwSignal<NodeView>` per node, copied out of the processor.
- `src/browser.rs` (wasm only): `BrowserClock` (`performance`) and `BrowserUrlOpener`.
- Browser-only code is gated on `cfg(target_arch = "wasm32")`, so the crate builds natively and
  its reactive parts (signals, the node table, the host on a fake timer) are tested with nextest,
  off any DOM; `src/host_browser_tests.rs` covers the real timer, clock and page event.
- `tests/native.rs`: native checks of the reactive layer, under nextest.
- `tests/browser.rs`: `wasm_bindgen_test` cases, built for `wasm32` only and run in headless
  Chrome.
- `tests/support/a11y.rs`, `aria.rs`: the four axe rules the accessibility suite names, in Rust,
  over a `DomSnapshot` (ARIA 1.2 tables in `aria.rs`); `dom_snapshot.rs` (wasm only) reads one
  from the rendered DOM. No CSS is read: contrast, landmarks and heading order are not checked.
- `examples/empty_mount.rs`: an empty view mounted on `<body>`; `just wasm-size` prints its
  release size after wasm-bindgen, raw and gzipped.

Gates: `just browser-test` runs the browser cases (pinned Chrome and chromedriver in CI) and fails
when fewer pass than `#[wasm_bindgen_test]` attributes are declared. `deny.toml` admits two
licenses for this crate's tree alone: `xxhash-rust` (BSL-1.0) and `base16` (CC0-1.0).

Rules: no `inner_html` anywhere; `a2ui-runtime` stays free of Leptos, wasm-bindgen and web-sys
(`just deps` checks the runtime's direct dependencies).
