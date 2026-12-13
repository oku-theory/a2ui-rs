# a2ui-leptos

Leptos renderer for [A2UI](https://github.com/a2ui-project/a2ui) v1.0 surfaces, driven by
[`a2ui-runtime`](https://crates.io/crates/a2ui-runtime). Client-side rendering in the browser
(`wasm32-unknown-unknown`) with Leptos 0.8 (`csr`, pinned exactly); no SSR, no hydration.

It renders the 18 components of the basic catalog as semantic HTML, with `a2ui-<component>`
classes and `data-variant`, no theme: your CSS owns the look. The page API (`Host::mount_surface`,
`inject_structural_css`, `BrowserClock`, `BrowserUrlOpener`) exists only on `wasm32`; natively the
crate builds and its reactive parts run, which is how they are tested.

## Usage

Add `a2ui-runtime` and `a2ui-catalog-basic` beside `a2ui-leptos`. The two crates have their
own error types, so the example's function returns a boxed error:

```rust
use a2ui_leptos::{Host, RendererRegistry, UrlPolicy, inject_structural_css};
use a2ui_runtime::{AgentMessage, MessageLimits};

fn start(parent: &web_sys::HtmlElement, text: &str) -> Result<(), Box<dyn std::error::Error>> {
    let host = Host::builder(a2ui_catalog_basic::fresh_catalog()?)
        .registry(RendererRegistry::basic())
        .url_policy(UrlPolicy::default())
        .on_outbound(|message| send_to_agent(message.to_json()))
        .on_error(|error| log_error(error))
        .build()?;
    inject_structural_css(None)?;
    let handle = host.mount_surface("main", parent)?;

    // For every message from the agent, while `host` and `handle` live:
    host.handle(AgentMessage::parse(text, &MessageLimits::default())?)?;
    keep_alive(host, handle);
    Ok(())
}
```

`send_to_agent`, `log_error` and `keep_alive` stand for your transport, logging and the place
the page keeps its host.

- `Host::builder(catalog)` takes the catalog surfaces use; `on_outbound` is required (it receives
  the actions and reports the renderer sends to the agent). In a browser the clock
  (`BrowserClock`, monotonic), the timer that expires calls to the agent, and the `openUrl` opener
  (`BrowserUrlOpener`, `noopener,noreferrer`) default to the page's.
- Keep `host` and `handle` alive while the surface shows: dropping the handle unmounts the
  surface; dropping the host cancels its timer and ends every call in flight `CANCELLED`.
- A call made while another runs (from `on_outbound`, an effect, a DOM event) is queued and runs
  next, so a callback may call the host again.
- `RendererRegistry` keys renderers by component type; register your own catalog's types with
  `register` or `with`. A type with no renderer shows a hidden `render-error` fallback and is
  reported to `on_error`.

## Rendering to HTML (`ssr`, native only)

With the `ssr` feature, `Host::render_surface_to_html(surface)` renders a surface as it stands to
an HTML string, natively and without a page, for render tests and static markup:

```rust
use std::sync::Arc;

use a2ui_leptos::{Host, RendererRegistry};
use a2ui_runtime::{AgentMessage, FixedClock, MessageLimits};

fn render(text: &str) -> Result<String, Box<dyn std::error::Error>> {
    let host = Host::builder(a2ui_catalog_basic::fresh_catalog()?)
        .registry(RendererRegistry::basic())
        .clock(Arc::new(FixedClock::new(0)))
        .on_outbound(|_| {})
        .build()?;
    host.handle(AgentMessage::parse(text, &MessageLimits::default())?)?;
    Ok(host.render_surface_to_html("main"))
}
```

- Outside a browser the host needs a `clock`. The string is a snapshot: the surface is not
  mounted and stays live for later messages; each render takes a fresh mount index for its ids.
- Effects do not run, so what a component does only in a page (focus, opening a dialog, a
  Slider's `aria-valuetext`) is absent. Leptos still spawns them on its process-wide executor:
  when there is none, the first render installs one that drops every task, after which
  `any_spawner::Executor::init_*` fails. A program with its own executor sets it first.
- The markup has no hydration markers: this crate does not hydrate.
- `ssr` is native only: on `wasm32` it would disable every event handler, so the build refuses
  it. If a browser build fails on that, `cargo tree -e features -i a2ui-leptos` names who
  enables it.

## Content safety

Agent strings reach the DOM only as text nodes or as values of a closed set of attributes; the
crate never sets `inner_html`. Text Markdown (`**strong**`, `*em*`, `` `code` ``) renders to a
closed set of inline elements; HTML, links and images stay text.

- **Media URLs** (`Image`, `Video`, `AudioPlayer`, a `Video` poster) pass `UrlPolicy`: `http`,
  `https` and relative references only, the scheme read as the browser's URL parser reads it and
  confirmed by the page's own parser. `UrlPolicy::narrowed` lets you refuse more (an origin
  allowlist also keeps tracking pixels out); it cannot widen the set. A refused URL makes no
  request: a refused Image, Video or AudioPlayer URL renders a hidden `span.a2ui-blocked` in
  place of the element, and a refused poster is left out while the video stays.
- **Referrer**: images carry `referrerpolicy="no-referrer"`. HTML gives `video` and `audio` no
  such attribute, so their requests follow the page's policy: to send no referrer, serve the page
  with `Referrer-Policy: no-referrer` (or the equivalent `<meta name="referrer">`).
- Video and AudioPlayer never autoplay and always have controls. Icons come from a closed table, or an
  `svgPath` that passes a path-grammar check; anything else is a hidden fallback.

## CSP

`inject_structural_css(nonce)` adds the structural CSS (layout, visually-hidden text, focus
outlines, forced colours, reduced motion; no colour, font or spacing) as one `<style>` element,
with your CSP style nonce when given. Under a policy that forbids inline style elements, serve
`STRUCTURAL_CSS` as a `.css` file and link it instead. The crate writes no `style` attribute: a
node's flex `weight` is set through the CSSOM, which `style-src-attr 'none'` allows. It evaluates
no script.

## Accessibility

Labels, descriptions and live regions follow the node's `accessibility` attributes; a hidden node
is `hidden`, `inert` and `aria-hidden`; Tabs follow the ARIA tabs keyboard model; Modal uses the
native `dialog` element; a failed check marks its control `aria-invalid` and names its message
in a polite live region, and an error blocks a Button with `aria-disabled` rather than
`disabled`. Targets: current Chrome, Firefox and Safari (`dialog`, `inert`), no polyfill.

**Captions:** the basic catalog has no captions or tracks property, so `Video` and `AudioPlayer`
render none. Captions and transcripts (WCAG 1.2) are the agent's content to supply, for example
as a `Text` beside the media.

The accessibility conformance cases run four axe-core rules, reimplemented in Rust over a snapshot
of the rendered DOM: `button-name`, `aria-valid-attr-value`, `aria-allowed-attr` and
`aria-hidden-focus`. Departures, all stricter than axe: an unknown `aria-*` attribute fails
`aria-valid-attr-value`; every id an id-list attribute names must exist exactly once;
`button-name` also checks `role="button"` elements; and only `inert` takes `aria-hidden` content
out of focus, since the `hidden` attribute can lose to author CSS.

**Not verified:** colour contrast, landmarks, heading order, focus order, and anything else that
needs computed styles, layout or a screen reader. Check those by hand or with axe-core in a
browser.

## Licence

Licensed under MIT or Apache-2.0, at your option.

The Icon glyphs are the 24 by 24 filled paths of
[Material Icons](https://github.com/google/material-design-icons) (`@material-design-icons/svg`
0.14.15), Copyright Google LLC, licensed under the Apache License 2.0.
