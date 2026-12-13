//! What the host reads from the browser: the time, and how a URL opens.

use a2ui_catalog_basic::UrlOpener;
use a2ui_runtime::Clock;
use leptos::wasm_bindgen::JsValue;

/// The browser's clock: monotonic milliseconds, read from `performance`.
///
/// `now_ms` is `performance.timeOrigin + performance.now()`, which a wall-clock step back does
/// not move back; without `performance` it reads `Date.now()`. The struct holds no JS handle,
/// so it is `Send + Sync` as the runtime's [`Clock`] requires.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BrowserClock;

impl Clock for BrowserClock {
    fn now_iso8601(&self) -> String {
        let ms = self.now_ms() as f64;
        String::from(js_sys::Date::new(&JsValue::from_f64(ms)).to_iso_string())
    }

    fn now_ms(&self) -> u64 {
        let ms = web_sys::window()
            .and_then(|window| window.performance())
            .map_or_else(js_sys::Date::now, |performance| {
                performance.time_origin() + performance.now()
            });
        // A float of epoch milliseconds: finite, non-negative, far below 2^53.
        ms.max(0.0) as u64
    }
}

/// Opens an allowed `openUrl` URL in a new browsing context, without an opener.
///
/// It calls `window.open(url, "_blank", "noopener,noreferrer")`, which a browser honours inside
/// the click's user activation; a blocked popup is the browser's to report.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BrowserUrlOpener;

impl UrlOpener for BrowserUrlOpener {
    fn open(&self, url: &str) {
        if let Some(window) = web_sys::window() {
            let _opened =
                window.open_with_url_and_target_and_features(url, "_blank", "noopener,noreferrer");
        }
    }
}
