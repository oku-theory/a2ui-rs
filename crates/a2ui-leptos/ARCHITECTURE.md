# a2ui-leptos

The Leptos renderer for A2UI v1.0 surfaces: it renders the node tree an `a2ui-runtime`
`MessageProcessor` resolves, in the browser, with Leptos `=0.8.23` in client-side rendering
(`csr`). Design: `docs/specs/2026-12-07-a2ui-rs-plan-6-design.md`; decisions 131 to 150:
`docs/adr/2026-12-13-leptos-renderer.md`.

- `src/host.rs`, `host_builder.rs`: `Host`, one processor in a `StoredValue`; every call queues
  an op (`queue.rs`, decision 139) and the outermost drains it, routing each `Outcome` whole
  (changes in one batch, then outbound, errors, settled). One timer (`timer.rs`) follows
  `next_deadline_ms`, spaced by `schedule.rs`; `visibilitychange` also runs `expire`. Dropping
  the host clears the timer and disposes the processor. `mount.rs`: `mount_surface`.
- `src/render.rs` (`ssr`, native only; `compile_error!` on wasm32): `render_surface_to_html`,
  the mount's `surface_view` rendered in a child owner of the host's, disposed after.
- `src/table.rs`, `view.rs`: one `RwSignal<NodeView>` per node, copied out of the processor.
- `src/registry.rs`: `RendererRegistry`, renderers by component type. `src/frame.rs`: `NodeCtx`
  and the frame every node gets (`data-*`, accessible name, description, hidden, checks region);
  `fallback.rs`: the hidden fallbacks; `a11y.rs`: label, description, live and hidden rules.
- `src/components/`: the 18 basic renderers; `url_policy.rs` judges media URLs, `icons.rs` holds
  the closed Material Icons table, `markdown.rs` the inline subset of Text.
- `src/style.rs` with `structural.css`; `src/browser.rs` (wasm only): `BrowserClock`,
  `BrowserUrlOpener`.
- Browser-only code is gated on `cfg(target_arch = "wasm32")`, so the crate builds natively and
  its reactive parts are tested with nextest off any DOM; `*_browser_tests.rs` cover the rest.
- `tests/browser.rs`: `wasm_bindgen_test` cases in headless Chrome, per component and for the
  vendored adapter and accessibility conformance suites (`tests/support/runner.rs`; per-case
  skips with a drift gate in `tests/support/skips.toml`).
- `tests/fixtures/ssr_goldens.json`: each run adapter case's server-rendered markup, checked
  natively (`support/golden_tests.rs`, `A2UI_BLESS=1` rewrites it) and against the mounted DOM
  in the browser (`support/parity.rs`); `support/host.rs` builds both paths' host.
- `tests/support/a11y.rs`, `aria.rs`: the four axe rules the suite names, in Rust, over a
  `DomSnapshot`; no CSS is read.
- `examples/empty_mount.rs`: `just wasm-size` fails when its gzipped release size passes the
  40 000 byte budget.

Gates: `just browser-test` fails when fewer pass than `#[wasm_bindgen_test]` attributes are
declared. `deny.toml` admits two licenses by crate name, workspace-wide, both through Leptos:
`xxhash-rust` (BSL-1.0) and `base16` (CC0-1.0).

Rules: no `inner_html` anywhere; agent strings reach the DOM as text or a closed attribute's
value; `a2ui-runtime` stays free of Leptos, wasm-bindgen and web-sys (`just deps`).
