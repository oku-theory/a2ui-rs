use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use a2ui_runtime::{AgentMessage, Catalog, FixedClock, MessageLimits, Prop};
use std::sync::atomic::{AtomicUsize, Ordering};

use leptos::prelude::{Dispose, GetUntracked, Owner, Set, Track};
use leptos::reactive::effect::ImmediateEffect;
use serde_json::{Value, json};
use speculoos::prelude::*;

use super::*;
use crate::ErrorKind;
use crate::test_support::create;

/// What the fake timer was asked: each delay set, the callback it holds, and the clears.
#[derive(Default)]
struct TimerLog {
    delays: Vec<u32>,
    pending: Option<Box<dyn FnOnce()>>,
    clears: usize,
}

/// A timer that runs nothing until the test fires it.
struct FakeTimer(Rc<RefCell<TimerLog>>);

impl Timer for FakeTimer {
    fn set(&self, delay_ms: u32, fire: Box<dyn FnOnce()>) -> Result<(), Error> {
        let mut log = self.0.borrow_mut();
        log.delays.push(delay_ms);
        log.pending = Some(fire);
        Ok(())
    }

    fn clear(&self) {
        let mut log = self.0.borrow_mut();
        log.pending = None;
        log.clears += 1;
    }
}

/// Everything the host handed its callbacks, in order.
#[derive(Default)]
struct Seen {
    sent: Vec<Value>,
    errors: Vec<ErrorKind>,
    settled: Vec<(String, Result<Value, String>)>,
}

/// A host on a fake timer and a fixed clock at 0, recording its callbacks.
struct Rig {
    host: Host,
    seen: Rc<RefCell<Seen>>,
    timer: Rc<RefCell<TimerLog>>,
    clock: Arc<FixedClock>,
}

impl Rig {
    fn new(timeout_ms: Option<u64>) -> Self {
        Self::with(timeout_ms, |_| {})
    }

    /// A rig whose `on_outbound` also hands each message to `extra`.
    fn with(timeout_ms: Option<u64>, extra: impl Fn(&Value) + 'static) -> Self {
        let seen = Rc::new(RefCell::new(Seen::default()));
        let timer = Rc::new(RefCell::new(TimerLog::default()));
        let clock = Arc::new(FixedClock::new(0));
        let (sent, errors, settled) = (Rc::clone(&seen), Rc::clone(&seen), Rc::clone(&seen));
        let mut builder = Host::builder(catalog())
            .on_outbound(move |message| {
                let json = message.to_json();
                sent.borrow_mut().sent.push(json.clone());
                extra(&json);
            })
            .on_error(move |error| errors.borrow_mut().errors.push(error.kind()))
            .on_settled(move |call| {
                let result = call
                    .result
                    .clone()
                    .map_err(|failure| failure.code().to_owned());
                settled
                    .borrow_mut()
                    .settled
                    .push((call.function_call_id.clone(), result));
            })
            .clock(Arc::clone(&clock) as Arc<dyn Clock>)
            .timer(Box::new(FakeTimer(Rc::clone(&timer))));
        if let Some(timeout_ms) = timeout_ms {
            builder = builder.call_timeout_ms(timeout_ms);
        }
        Self {
            host: builder.build().unwrap(),
            seen,
            timer,
            clock,
        }
    }

    /// Runs the timer's callback, as the browser would at its deadline.
    fn fire(&self) {
        let fire = self.timer.borrow_mut().pending.take().unwrap();
        fire();
    }

    fn settled(&self) -> Vec<(String, Result<Value, String>)> {
        self.seen.borrow().settled.clone()
    }

    /// The id of the one `callAgentFunction` sent so far.
    fn call_id(&self) -> String {
        let seen = self.seen.borrow();
        let calls: Vec<&Value> = seen
            .sent
            .iter()
            .filter_map(|message| message.get("callAgentFunction"))
            .collect();
        assert_that!(calls).has_length(1);
        calls[0]["functionCallId"].as_str().unwrap().to_owned()
    }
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

fn message(value: Value) -> AgentMessage {
    AgentMessage::from_json(&value, &MessageLimits::default()).unwrap()
}

/// Surface `s`: one text whose value the agent computes.
fn asking() -> AgentMessage {
    asking_on("s")
}

/// Surface `surface`: one text whose value the agent computes.
fn asking_on(surface: &str) -> AgentMessage {
    message(json!({"version": "1.0", "createSurface": {
        "surfaceId": surface, "catalogId": a2ui_catalog_basic::CATALOG_ID,
        "components": [{"id": "root", "component": "Text",
            "text": {"@call": "ask", "args": {}}}]}}))
}

fn answer(id: &str, value: Value) -> AgentMessage {
    message(json!({"version": "1.0",
        "agentFunctionResponse": {"functionCallId": id, "value": value}}))
}

/// The value of the `text` binding the table holds for the root of surface `s`.
fn root_text(host: &Host) -> Option<Value> {
    let inner = host.inner();
    let root = inner
        .processor
        .try_with_value(|processor| processor.root("s"))
        .flatten()
        .unwrap();
    let signal = inner.table.borrow().signal(root).unwrap();
    match signal.get_untracked().prop("text") {
        Some(Prop::Binding { value, .. }) => Some(value.clone()),
        _ => None,
    }
}

#[test]
fn build_without_on_outbound_is_missing_outbound() {
    let error = Host::builder(catalog())
        .clock(Arc::new(FixedClock::new(0)))
        .build()
        .unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::MissingOutbound);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn build_natively_without_clock_is_missing_clock() {
    let error = Host::builder(catalog())
        .on_outbound(|_| {})
        .build()
        .unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::MissingClock);
}

#[test]
fn handle_create_surface_fills_the_table() {
    let rig = Rig::new(None);

    rig.host.handle(message(create())).unwrap();

    assert_that!(rig.host.inner().table.borrow().len()).is_equal_to(3);
    assert_that!(rig.seen.borrow().sent).is_empty();
}

#[test]
fn handle_refused_message_sends_an_error_and_reports_it() {
    let rig = Rig::new(None);

    let result = rig
        .host
        .handle(message(json!({"version": "1.0", "createSurface": {
        "surfaceId": "s", "catalogId": a2ui_catalog_basic::CATALOG_ID,
        "components": [{"id": "root", "component": "Text",
            "text": {"@call": "nope", "args": {}}}]}})));

    assert_that!(result).is_ok();
    let seen = rig.seen.borrow();
    assert_that!(seen.sent).has_length(1);
    assert_that!(seen.sent[0].get("error")).is_some();
    assert_that!(seen.errors).is_equal_to(vec![ErrorKind::Runtime]);
}

#[test]
fn handle_answer_settles_the_call_and_updates_the_view() {
    let rig = Rig::new(None);
    rig.host.handle(asking()).unwrap();
    let id = rig.call_id();

    rig.host.handle(answer(&id, json!("Hello"))).unwrap();

    assert_that!(rig.settled()).is_equal_to(vec![(id, Ok(json!("Hello")))]);
    assert_that!(root_text(&rig.host)).is_equal_to(Some(json!("Hello")));
}

#[test]
fn handle_failed_answer_settles_the_failure_and_reports_it() {
    let rig = Rig::new(None);
    rig.host.handle(asking()).unwrap();
    let id = rig.call_id();

    rig.host
        .handle(message(json!({"version": "1.0", "agentFunctionResponse": {
            "functionCallId": id, "error": {"code": "EXECUTION_ERROR", "message": "down"}}})))
        .unwrap();

    assert_that!(rig.settled()).is_equal_to(vec![(id, Err("EXECUTION_ERROR".to_owned()))]);
    assert_that!(rig.seen.borrow().errors).is_equal_to(vec![ErrorKind::Runtime]);
}

#[test]
fn handle_after_the_processor_is_disposed_is_disposed_and_reports_the_second_failure() {
    let rig = Rig::new(None);
    rig.host.inner().processor.dispose();

    let error = rig.host.handle(message(create())).unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::Disposed);
    // The expire before the message failed first; the message's own failure goes to `on_error`.
    assert_that!(rig.seen.borrow().errors).is_equal_to(vec![ErrorKind::Disposed]);
}

#[test]
fn call_from_on_outbound_runs_after_the_current_op() {
    let slot: Rc<RefCell<Option<Rc<Host>>>> = Rc::default();
    let order = Rc::new(RefCell::new(Vec::new()));
    let (host_slot, log) = (Rc::clone(&slot), Rc::clone(&order));
    let rig = Rig::with(None, move |sent| {
        let Some(id) = sent["callAgentFunction"]["functionCallId"].as_str() else {
            return;
        };
        let host = host_slot.borrow().clone().unwrap();
        let queued = host.handle(answer(id, json!("Hi")));
        log.borrow_mut().push(format!("queued {}", queued.is_ok()));
    });
    let Rig { host, seen, .. } = rig;
    let host = Rc::new(host);
    *slot.borrow_mut() = Some(Rc::clone(&host));

    host.handle(asking()).unwrap();
    order
        .borrow_mut()
        .push(format!("settled {}", seen.borrow().settled.len()));
    slot.borrow_mut().take();

    assert_that!(order.borrow().clone())
        .is_equal_to(vec!["queued true".to_owned(), "settled 1".to_owned()]);
    assert_that!(root_text(&host)).is_equal_to(Some(json!("Hi")));
}

#[test]
fn timer_set_at_the_call_deadline_times_the_call_out() {
    let rig = Rig::new(Some(5000));
    rig.host.handle(asking()).unwrap();
    let id = rig.call_id();
    assert_that!(rig.timer.borrow().delays.last()).is_equal_to(Some(&5000));

    rig.clock.advance(5000);
    rig.fire();

    assert_that!(rig.settled()).is_equal_to(vec![(id, Err("TIMEOUT".to_owned()))]);
    assert_that!(rig.timer.borrow().pending.is_none()).is_true();
}

#[test]
fn expire_inside_the_back_off_runs_no_pass() {
    let rig = Rig::new(Some(500));
    rig.host.handle(asking_on("a")).unwrap();
    rig.clock.advance(300);
    rig.host.handle(asking_on("b")).unwrap();
    rig.clock.advance(200);
    rig.fire();
    assert_that!(rig.settled()).has_length(1);
    assert_that!(rig.timer.borrow().delays.last()).is_equal_to(Some(&MIN_EXPIRE_DELAY));

    rig.clock.advance(600);
    rig.host.expire().unwrap();
    assert_that!(rig.settled()).has_length(1);
    assert_that!(rig.timer.borrow().delays.last()).is_equal_to(Some(&400));

    rig.clock.advance(400);
    rig.host.expire().unwrap();
    assert_that!(rig.settled()).has_length(2);
}

#[test]
fn expire_with_no_call_due_starts_no_back_off() {
    let rig = Rig::new(Some(200));
    rig.host.handle(message(create())).unwrap();
    rig.clock.advance(10);

    rig.host.handle(asking_on("t")).unwrap();

    assert_that!(rig.timer.borrow().delays.last()).is_equal_to(Some(&200));
}

/// The back-off interval as a timer delay.
const MIN_EXPIRE_DELAY: u32 = 1000;

#[test]
fn handle_expires_the_late_calls_first() {
    let rig = Rig::new(Some(500));
    rig.host.handle(asking()).unwrap();
    let id = rig.call_id();
    rig.clock.advance(2000);

    rig.host.handle(answer(&id, json!("late"))).unwrap();

    let settled = rig.settled();
    assert_that!(settled[0]).is_equal_to((id, Err("TIMEOUT".to_owned())));
    assert_that!(root_text(&rig.host)).is_equal_to(Some(Value::Null));
}

#[test]
fn drop_clears_the_timer_and_ends_the_calls() {
    let rig = Rig::new(Some(5000));
    rig.host.handle(asking()).unwrap();
    let id = rig.call_id();
    let Rig {
        host, seen, timer, ..
    } = rig;
    let clears = timer.borrow().clears;

    drop(host);

    assert_that!(timer.borrow().clears).is_greater_than(clears);
    assert_that!(timer.borrow().pending.is_none()).is_true();
    assert_that!(seen.borrow().settled.clone())
        .is_equal_to(vec![(id, Err("CANCELLED".to_owned()))]);
}

#[test]
fn unmount_drops_the_live_watchers_to_zero() {
    let rig = Rig::new(None);
    let mounted = rig.host.mount_surface("s").unwrap();
    rig.host.handle(message(create())).unwrap();
    assert_that!(rig.host.live_watchers()).is_greater_than(3);

    drop(mounted);

    assert_that!(rig.host.live_watchers()).is_equal_to(0);
}

#[test]
fn unmount_cancels_the_surface_calls() {
    let rig = Rig::new(None);
    let mounted = rig.host.mount_surface("s").unwrap();
    rig.host.handle(asking()).unwrap();
    let id = rig.call_id();

    drop(mounted);

    assert_that!(rig.settled()).is_equal_to(vec![(id, Err("CANCELLED".to_owned()))]);
}

#[test]
fn mount_surface_twice_is_already_mounted_until_unmounted() {
    let rig = Rig::new(None);
    let first = rig.host.mount_surface("s").unwrap();

    let error = rig.host.mount_surface("s").unwrap_err();
    drop(first);
    let again = rig.host.mount_surface("s");

    assert_that!(error.kind()).is_equal_to(ErrorKind::AlreadyMounted);
    assert_that!(again).is_ok();
}

#[test]
fn unmount_handle_outliving_the_host_does_nothing() {
    let rig = Rig::new(None);
    let mounted = rig.host.mount_surface("s").unwrap();
    let Rig { host, seen, .. } = rig;
    drop(host);
    let errors = seen.borrow().errors.len();

    drop(mounted);

    assert_that!(seen.borrow().errors.len()).is_equal_to(errors);
}

#[test]
fn unmount_disposes_the_node_signals_so_a_stale_set_runs_no_effect() {
    let rig = Rig::new(None);
    let mounted = rig.host.mount_surface("s").unwrap();
    rig.host.handle(message(create())).unwrap();
    let inner = rig.host.inner();
    let root = inner
        .processor
        .try_with_value(|processor| processor.root("s"))
        .flatten()
        .unwrap();
    let signal = inner.table.borrow().signal(root).unwrap();
    let runs = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&runs);
    let _effect = Owner::new().with(|| {
        ImmediateEffect::new(move || {
            signal.track();
            counted.fetch_add(1, Ordering::SeqCst);
        })
    });
    let before = runs.load(Ordering::SeqCst);

    drop(mounted);
    let refused = signal.try_set(crate::test_support::view_with(&[]));

    assert_that!(refused).is_some();
    assert_that!(runs.load(Ordering::SeqCst)).is_equal_to(before);
}

#[test]
fn handle_change_the_table_cannot_apply_is_an_error_after_routing() {
    let rig = Rig::new(Some(5000));
    rig.host.handle(asking()).unwrap();
    let id = rig.call_id();
    let inner = rig.host.inner();
    let root = inner
        .processor
        .try_with_value(|processor| processor.root("s"))
        .flatten()
        .unwrap();
    NodeTable::apply(&inner.table, vec![crate::view::ViewChange::Destroyed(root)]).unwrap();

    let error = rig.host.handle(answer(&id, json!("Hello"))).unwrap_err();

    assert_that!(error.kind()).is_equal_to(ErrorKind::UnknownNode);
    assert_that!(rig.settled()).is_equal_to(vec![(id, Ok(json!("Hello")))]);
    assert_that!(rig.timer.borrow().pending.is_none()).is_true();
}

#[test]
fn unmount_handle_dropped_mid_drain_lets_the_surface_mount_again() {
    let slot: Rc<RefCell<Option<(Host, UnmountHandle)>>> = Rc::default();
    let remounted: Rc<RefCell<Option<Result<UnmountHandle, Error>>>> = Rc::default();
    let (taken, result) = (Rc::clone(&slot), Rc::clone(&remounted));
    let rig = Rig::with(Some(5000), move |_| {
        if let Some((host, handle)) = taken.borrow_mut().take() {
            drop(handle);
            *result.borrow_mut() = Some(host.mount_surface("s"));
        }
    });
    let handle = rig.host.mount_surface("s").unwrap();
    let host = Host {
        inner: Rc::clone(&rig.host.inner),
    };
    *slot.borrow_mut() = Some((host, handle));

    rig.host.handle(asking()).unwrap();

    let remounted = remounted.borrow_mut().take().unwrap();
    assert_that!(remounted.is_ok()).is_true();
    assert_that!(rig.host.live_watchers()).is_greater_than(0);
    assert_that!(rig.settled()).is_empty();
}
