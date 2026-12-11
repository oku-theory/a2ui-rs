# a2ui-catalog-basic

The A2UI v1.0 basic catalog: 18 components and 14 functions, as published upstream.

- `catalog.json`: the published document, copied by `vendor/sync.sh` with upstream's
  `LICENSE-A2UI` (and `NOTICE-A2UI` when upstream has a `NOTICE`); never edit it by hand.
  The crate is licensed Apache-2.0 only, as that document is.
- `src/lib.rs`: `CATALOG_ID`, `CATALOG_JSON` and `catalog()`, which loads it with
  `Catalog::parse` once, keeps it in a `OnceLock`, and returns the shared `&'static Catalog`;
  only success is kept, so a load error is owned and fresh on each call. `fresh_catalog()`
  parses an owned, independent `Catalog` each call, for hosts that need one (`Catalog` is not `Clone`).
- `src/options.rs`: `BasicOptions` (`Locale`, `UrlOpener`; default `EnUs`, `NoOpener`).
- `src/locale.rs`: `Locale` (plural category, separators, currency, default decimals, month
  and weekday names typed with `time`, AM/PM), `PluralCategory`, `CurrencyFormat`, `EnUs`.
  `lib.rs` re-exports `time::{Month, Weekday}` for hosts implementing `Locale`.
- `src/functions/`: `functions(registry, options)` binds each implementation on `catalog()`;
  an absent argument reads as `null`. `validators`: `required`, `length` (code points, array
  items), `numeric`, `email`, `regex` (`DialectRegex`, its errors returned), each
  `{"valid": bool}` and nothing else on failure; only `email` adds its own `code` (`INVALID_EMAIL`)
  and default `message`, as upstream's fixtures expect. A rule's `message` overrides it, the `code`
  stays; nothing here localizes.
  `logic`: `and`/`or` (at least 2 `values`), `not`, via `coerce::boolean`.
  `text`: `formatString` (`CallContext::interpolate`), `openUrl` (`http`, `https`, `mailto`,
  `tel` only, then the opener; returns `null`). `number`: `formatNumber`, `formatCurrency`
  (the shortest decimal of the `f64` rounded half away from zero, decimals clamped to 0-20).
  `plural`: `pluralize` (explicit `zero`/`one`/`two`, then the locale category, then `other`).
  `date`: `formatDate`; `time` parses RFC 3339, offset-less or date-only input, our printer
  writes TR35 tokens in the written offset's wall clock, `"ISO"` in UTC; unreadable input, or
  a year outside 0-9999, is `""`.
  No clock or host time zone is read. `a2ui-conformance` runs `functions.yaml` on them.

Depends on: `a2ui-runtime`, `serde_json`, `time` (parsing and macros only).

Semver: `Month` and `Weekday` are `time` 0.3's own types, so moving to `time` 0.4 is a breaking
release of this crate. `Locale` is a public trait hosts implement: a method added later needs a
default body, or the addition breaks them.
