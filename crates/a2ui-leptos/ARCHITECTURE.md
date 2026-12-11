# a2ui-leptos

The Leptos renderer for A2UI v1.0 surfaces (Plan 6): it renders the node tree an
`a2ui-runtime` `MessageProcessor` resolves, in the browser, with Leptos `=0.8.23` in client-side
rendering (`csr`, `default-features = false`). The design is
`docs/specs/2026-12-07-a2ui-rs-plan-6-design.md`; the plan is
`docs/plans/2026-12-07-a2ui-rs-plan-6-leptos.md`.

- `src/lib.rs`: the crate root and its documentation.
- Browser-only code is gated on `cfg(target_arch = "wasm32")`, so the crate builds natively and
  its reactive parts (signals, the node table) are tested with nextest, off any DOM.
- `tests/native.rs`: native checks of the reactive layer, under nextest.
- `tests/browser.rs`: `wasm_bindgen_test` cases, built for `wasm32` only and run in headless
  Chrome.
- `examples/empty_mount.rs`: an empty view mounted on `<body>`; `just wasm-size` prints its
  release size after wasm-bindgen, raw and gzipped.

Gates: `just browser-test` runs the browser cases (pinned Chrome and chromedriver in CI) and fails
when fewer pass than `#[wasm_bindgen_test]` attributes are declared. `deny.toml` admits two
licenses for this crate's tree alone: `xxhash-rust` (BSL-1.0) and `base16` (CC0-1.0).

Rules: no `inner_html` anywhere; `a2ui-runtime` stays free of Leptos, wasm-bindgen and web-sys
(`just deps` checks the runtime's direct dependencies).
