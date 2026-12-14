# a2ui-rs Plan 7 design: `a2ui-leptos` server-side rendering

**Task:** t-2225 (slider). **Consumer:** oku's Rust/wasm webxdc client (oku t-2225), which tests
its rendering natively, without a browser.

## Problem

`a2ui-leptos` 0.5.1 renders only into a page (`Host::mount_surface`, `csr`). A consumer that
wants to assert what a surface renders, or to emit static markup, needs a browser. The renderer
already composes its views from reactive reads with no DOM access outside event handlers and
effects, so the same view can render to a string.

## Decisions

151. **An additive `ssr` feature, native only.** `ssr = ["leptos/ssr"]`. Cargo features must be
     additive, and natively Leptos 0.8.23 renders a view to HTML with `csr` and `ssr` both on
     (spike, 2026-12-13), so a workspace may mount in one crate and render in another. On wasm,
     though, `ssr` makes tachys skip every event handler and property, and the first one a mounted
     view builds panics: a `compile_error!` refuses `ssr` on `wasm32`, so feature unification
     cannot break a browser build unnoticed. The ticket's "exclusive with `csr`" is superseded.
152. **One entry point, `Host::render_surface_to_html(&self, surface: &str) -> String`.** It is
     infallible as a mount's view is: an absent surface or root renders the empty surface element,
     and a renderer's error goes to `on_error` with its fallback rendered, exactly as in a page.
153. **A snapshot, not a mount.** Rendering does not mark the surface mounted, does not touch its
     nodes or calls, and disposes its reactive scope (a child owner of the host's) once the string
     is built. A later update and render shows the new state.
154. **Effects do not run.** What a component does only in a page (focus, `showModal`, the
     CSSOM weight, a Slider's `aria-valuetext`) is absent from the string; the markup is the element
     tree, attributes and text. Leptos still spawns effects on its executor: when the process has
     none, the first render installs one that drops every task.
155. **Ids take a fresh mount index**, from the counter mounts use, so ids stay unique among the
     surfaces of one page; a test compares ids by structure, not by index.
156. **Parity goes through golden files.** A browser cannot render with `ssr` (151), so the two
     paths meet in `tests/fixtures/ssr_goldens.json`: natively, every `RUN` adapter case's leading
     messages are rendered with `render_surface_to_html` and must equal the golden markup
     (`A2UI_BLESS=1` rewrites it); in the browser, the same messages are mounted and the live
     `DomSnapshot` must equal the golden markup's, parsed by a `DOMParser`. Ids are
     compared without their mount index; only the effect-written attributes (154) are exempt.
157. **The `csr` build is unchanged**: the wasm size budget is measured without `ssr`.

## Out of scope

Hydration (`hydrate`), streaming SSR, and an SSR server integration.
