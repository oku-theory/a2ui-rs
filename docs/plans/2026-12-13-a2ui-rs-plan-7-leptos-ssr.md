# a2ui-rs Plan 7: `a2ui-leptos` server-side rendering

**Parent task:** t-2225. **Design:** `docs/specs/2026-12-13-a2ui-rs-plan-7-design.md`
(decisions 151 to 157). **Rules:** AGENTS.md; TDD; mutation-verify each new assertion at the
production site; ADR-015.

## Tasks

- **T1 (t-2226) — the feature and the entry point.** `ssr` feature; `Host::render_surface_to_html` in
  `src/render.rs` with native tests (`render_tests.rs`): a created surface, an absent one, a
  later update, no mount, a custom renderer. Native `just test` and clippy run with
  `--all-features`.
- **T2 (t-2227) — parity.** `compile_error!` for `ssr` on `wasm32`; golden markup
  `tests/fixtures/ssr_goldens.json` for every `RUN` adapter case's leading messages, checked
  natively against `render_surface_to_html` (`support/golden_tests.rs`, bless with `A2UI_BLESS=1`)
  and in the browser against the mounted view (`ssr_goldens_run_cases_mount_to_their_golden_markup`
  in `tests/browser.rs`). The case host is shared by both (`support/host.rs`).
- **T3 (t-2228) — docs and release.** README (usage), ARCHITECTURE (the render path), CHANGELOG via
  release-plz; review roster; PR; release (semver-checks decides the version).
