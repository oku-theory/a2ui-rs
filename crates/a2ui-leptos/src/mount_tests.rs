use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use leptos::prelude::{GetUntracked, Owner, Set, Track, WithValue};
use leptos::reactive::effect::ImmediateEffect;
use speculoos::prelude::*;

use super::super::tests::{Rig, asking, message};
use super::*;
use crate::ErrorKind;
use crate::test_support::create;

#[test]
fn unmount_drops_the_live_watchers_to_zero() {
    let rig = Rig::new(None);
    let mounted = rig.host.reserve("s").map(|(handle, _)| handle).unwrap();
    rig.host.handle(message(create())).unwrap();
    assert_that!(rig.host.live_watchers()).is_greater_than(3);

    drop(mounted);

    assert_that!(rig.host.live_watchers()).is_equal_to(0);
}

#[test]
fn reserve_root_follows_the_surface_and_is_disposed_on_unmount() {
    let rig = Rig::new(None);
    let (mounted, root) = rig.host.reserve("s").unwrap();
    assert_that!(root.try_get_untracked()).is_equal_to(Some(None));

    rig.host.handle(message(create())).unwrap();
    let held = rig
        .host
        .inner()
        .processor
        .with_value(|processor| processor.root("s"));
    assert_that!(held).is_some();
    assert_that!(root.try_get_untracked()).is_equal_to(Some(held));

    drop(mounted);

    assert_that!(root.try_get_untracked()).is_none();
}

#[test]
fn unmount_cancels_the_surface_calls() {
    let rig = Rig::new(None);
    let mounted = rig.host.reserve("s").map(|(handle, _)| handle).unwrap();
    rig.host.handle(asking()).unwrap();
    let id = rig.call_id();

    drop(mounted);

    assert_that!(rig.settled()).is_equal_to(vec![(id, Err("CANCELLED".to_owned()))]);
}

#[test]
fn mount_surface_twice_is_already_mounted_until_unmounted() {
    let rig = Rig::new(None);
    let first = rig.host.reserve("s").map(|(handle, _)| handle).unwrap();

    let error = rig.host.reserve("s").map(|(handle, _)| handle).unwrap_err();
    drop(first);
    let again = rig.host.reserve("s").map(|(handle, _)| handle);

    assert_that!(error.kind()).is_equal_to(ErrorKind::AlreadyMounted);
    assert_that!(again).is_ok();
}

#[test]
fn unmount_handle_outliving_the_host_does_nothing() {
    let rig = Rig::new(None);
    let mounted = rig.host.reserve("s").map(|(handle, _)| handle).unwrap();
    let Rig { host, seen, .. } = rig;
    drop(host);
    let errors = seen.borrow().errors.len();

    drop(mounted);

    assert_that!(seen.borrow().errors.len()).is_equal_to(errors);
}

#[test]
fn unmount_disposes_the_node_signals_so_a_stale_set_runs_no_effect() {
    let rig = Rig::new(None);
    let mounted = rig.host.reserve("s").map(|(handle, _)| handle).unwrap();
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
fn unmount_handle_dropped_mid_drain_lets_the_surface_mount_again() {
    let slot: Rc<RefCell<Option<(Host, UnmountHandle)>>> = Rc::default();
    let remounted: Rc<RefCell<Option<Result<UnmountHandle, Error>>>> = Rc::default();
    let (taken, result) = (Rc::clone(&slot), Rc::clone(&remounted));
    let rig = Rig::with(Some(5000), move |_| {
        if let Some((host, handle)) = taken.borrow_mut().take() {
            drop(handle);
            *result.borrow_mut() = Some(host.reserve("s").map(|(handle, _)| handle));
        }
    });
    let handle = rig.host.reserve("s").map(|(handle, _)| handle).unwrap();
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
