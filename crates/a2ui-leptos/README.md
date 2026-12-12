# a2ui-leptos

Leptos renderer for [A2UI](https://github.com/a2ui-project/a2ui) v1.0 surfaces, driven by
[`a2ui-runtime`](https://crates.io/crates/a2ui-runtime). Client-side rendering in the browser
(`wasm32-unknown-unknown`) with Leptos 0.8.

Status: under construction; the rendering API lands in the next releases.

## Accessibility checks

The accessibility conformance cases run four axe-core rules, reimplemented in Rust over a snapshot
of the rendered DOM: `button-name`, `aria-valid-attr-value`, `aria-allowed-attr` and
`aria-hidden-focus`. Departures, all stricter than axe: an unknown `aria-*` attribute fails
`aria-valid-attr-value`; every id an id-list attribute names must exist exactly once;
`button-name` also checks `role="button"` elements; and only `inert` takes `aria-hidden` content
out of focus, since the `hidden` attribute can lose to author CSS.

Not verified: colour contrast, landmarks, heading order, focus order, and anything else that needs
computed styles, layout or a screen reader. Check those by hand or with axe-core in a browser.

Licensed under MIT or Apache-2.0, at your option.
