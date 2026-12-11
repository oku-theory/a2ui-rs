//! Native checks: the reactive layer the renderer builds on runs without a browser.
#![cfg(not(target_arch = "wasm32"))]

use leptos::prelude::{Get, Owner, RwSignal, Set};
use speculoos::prelude::*;

#[test]
fn rw_signal_native_set_reads_new_value() {
    let owner = Owner::new();
    owner.with(|| {
        let signal = RwSignal::new(1_u32);
        signal.set(2);
        assert_that!(signal.get()).is_equal_to(2);
    });
}
