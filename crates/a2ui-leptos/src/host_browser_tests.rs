#![expect(
    clippy::unwrap_used,
    reason = "a test file: clippy's test allowance misses #[wasm_bindgen_test] cases"
)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use a2ui_runtime::{AgentMessage, Catalog, FixedClock, MessageLimits};
use leptos::prelude::document;
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

use super::*;
use crate::MIN_EXPIRE_INTERVAL_MS;
use crate::browser::BrowserClock;
use crate::timer::BrowserTimer;

wasm_bindgen_test_configure!(run_in_browser);

/// Resolves after `ms` of the page's own timers.
async fn sleep(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms)
            .unwrap();
    });
    JsFuture::from(promise).await.unwrap();
}

/// The basic catalog plus `ask`, a function the renderer leaves to the agent.
fn catalog() -> Catalog {
    let mut document: Value = serde_json::from_str(a2ui_catalog_basic::CATALOG_JSON).unwrap();
    document["functions"]["ask"] = json!({"type": "object", "properties": {
        "@call": {"const": "ask"}, "args": {"type": "object"}}});
    document["$defs"]["anyFunction"]["oneOf"]
        .as_array_mut()
        .unwrap()
        .push(json!({"$ref": "#/functions/ask"}));
    Catalog::from_json(&document, None, None).unwrap()
}

/// Surface `s`: one text whose value the agent computes.
fn asking() -> AgentMessage {
    let value = json!({"version": "1.0", "createSurface": {
        "surfaceId": "s", "catalogId": a2ui_catalog_basic::CATALOG_ID,
        "components": [{"id": "root", "component": "Text",
            "text": {"@call": "ask", "args": {}}}]}});
    AgentMessage::from_json(&value, &MessageLimits::default()).unwrap()
}

/// A timer the page never fires: the test runs the expire itself.
struct Idle;

impl Timer for Idle {
    fn set(&self, _delay_ms: u32, _fire: Box<dyn FnOnce()>) -> Result<(), Error> {
        Ok(())
    }

    fn clear(&self) {}
}

/// The failure codes of the calls `host` settled, recorded as they come.
fn recording(builder: HostBuilder) -> (Host, Rc<RefCell<Vec<String>>>) {
    let codes = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&codes);
    let host = builder
        .on_outbound(|_| {})
        .on_settled(move |call| {
            let code = call
                .result
                .as_ref()
                .map_or_else(|failure| failure.code().to_owned(), |_| "ok".to_owned());
            seen.borrow_mut().push(code);
        })
        .build()
        .unwrap();
    (host, codes)
}

#[wasm_bindgen_test]
async fn browser_timer_fires_the_expire_at_the_deadline() {
    let (host, codes) = recording(Host::builder(catalog()).call_timeout_ms(50));
    host.handle(asking()).unwrap();
    assert_that!(codes.borrow().clone()).is_empty();

    sleep(MIN_EXPIRE_INTERVAL_MS as i32 + 300).await;

    assert_that!(codes.borrow().clone()).is_equal_to(vec!["TIMEOUT".to_owned()]);
}

#[wasm_bindgen_test]
async fn browser_timer_set_again_fires_only_the_second() {
    let timer = BrowserTimer::default();
    let fired = Rc::new(RefCell::new(Vec::new()));
    let (first, second) = (Rc::clone(&fired), Rc::clone(&fired));

    timer
        .set(10, Box::new(move || first.borrow_mut().push(1)))
        .unwrap();
    timer
        .set(20, Box::new(move || second.borrow_mut().push(2)))
        .unwrap();
    sleep(100).await;

    assert_that!(fired.borrow().clone()).is_equal_to(vec![2]);
}

#[wasm_bindgen_test]
async fn browser_timer_cleared_fires_nothing() {
    let timer = BrowserTimer::default();
    let fired = Rc::new(RefCell::new(0));
    let count = Rc::clone(&fired);

    timer
        .set(10, Box::new(move || *count.borrow_mut() += 1))
        .unwrap();
    timer.clear();
    sleep(100).await;

    assert_that!(*fired.borrow()).is_equal_to(0);
}

#[wasm_bindgen_test]
fn visibility_change_runs_the_expire() {
    let clock = Arc::new(FixedClock::new(0));
    let builder = Host::builder(catalog())
        .clock(Arc::clone(&clock) as Arc<dyn Clock>)
        .call_timeout_ms(500)
        .timer(Box::new(Idle));
    let (host, codes) = recording(builder);
    host.handle(asking()).unwrap();
    clock.advance(2000);

    let init = web_sys::EventInit::new();
    init.set_bubbles(true);
    let event = web_sys::Event::new_with_event_init_dict("visibilitychange", &init).unwrap();
    document().dispatch_event(&event).unwrap();

    assert_that!(codes.borrow().clone()).is_equal_to(vec!["TIMEOUT".to_owned()]);
    drop(host);
}

#[wasm_bindgen_test]
fn visibility_change_after_the_host_is_dropped_does_nothing() {
    let clock = Arc::new(FixedClock::new(0));
    let builder = Host::builder(catalog())
        .clock(Arc::clone(&clock) as Arc<dyn Clock>)
        .call_timeout_ms(500)
        .timer(Box::new(Idle));
    let (host, codes) = recording(builder);
    host.handle(asking()).unwrap();
    drop(host);
    let settled = codes.borrow().len();

    let event = web_sys::Event::new("visibilitychange").unwrap();
    document().dispatch_event(&event).unwrap();

    assert_that!(codes.borrow().len()).is_equal_to(settled);
}

#[wasm_bindgen_test]
fn browser_clock_reads_epoch_milliseconds_and_iso_text() {
    let clock = BrowserClock;

    let first = clock.now_ms();
    let second = clock.now_ms();
    let text = clock.now_iso8601();

    assert_that!(first).is_greater_than(1_600_000_000_000);
    assert_that!(second).is_greater_than_or_equal_to(first);
    assert_that!(text.ends_with('Z')).is_true();
    assert_that!(text.len()).is_equal_to(24);
}
