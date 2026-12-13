use std::cell::RefCell;
use std::rc::Rc;

use speculoos::prelude::*;

use super::*;

#[test]
fn run_idle_runs_the_op_and_drains() {
    let queue = Queue::default();
    let seen = RefCell::new(Vec::new());
    let result: Result<(), String> = queue.run(
        [1],
        |op| {
            seen.borrow_mut().push(op);
            Ok(())
        },
        ignore,
    );
    assert_that!(result).is_ok();
    assert_that!(seen.into_inner()).is_equal_to(vec![1]);
}

#[test]
fn run_several_ops_runs_them_in_order() {
    let queue = Queue::default();
    let seen = RefCell::new(Vec::new());
    let _: Result<(), String> = queue.run(
        [1, 2, 3],
        |op| {
            seen.borrow_mut().push(op);
            Ok(())
        },
        ignore,
    );
    assert_that!(seen.into_inner()).is_equal_to(vec![1, 2, 3]);
}

#[test]
fn run_reentrant_op_is_queued_and_runs_once_after_the_current_one() {
    let queue = Rc::new(Queue::default());
    let seen = Rc::new(RefCell::new(Vec::new()));
    let inner = Rc::clone(&queue);
    let log = Rc::clone(&seen);
    let result: Result<(), String> = queue.run(
        [1],
        move |op| {
            log.borrow_mut().push(format!("start {op}"));
            if op == 1 {
                let nested: Result<(), String> = inner.run(
                    [2],
                    |_| {
                        panic!("a nested call never runs its op itself");
                    },
                    ignore,
                );
                assert_that!(nested).is_ok();
            }
            log.borrow_mut().push(format!("end {op}"));
            Ok(())
        },
        ignore,
    );
    assert_that!(result).is_ok();
    assert_that!(seen.borrow().clone()).is_equal_to(vec![
        "start 1".to_owned(),
        "end 1".to_owned(),
        "start 2".to_owned(),
        "end 2".to_owned(),
    ]);
}

#[test]
fn run_failing_op_returns_the_first_error_spills_the_rest_and_drains() {
    let queue = Queue::default();
    let seen = RefCell::new(Vec::new());
    let spilled = RefCell::new(Vec::new());
    let result = queue.run(
        [1, 2, 3],
        |op| {
            seen.borrow_mut().push(op);
            if op == 1 {
                Ok(())
            } else {
                Err(format!("op {op}"))
            }
        },
        |error| spilled.borrow_mut().push(error),
    );
    assert_that!(result).is_equal_to(Err("op 2".to_owned()));
    assert_that!(spilled.into_inner()).is_equal_to(vec!["op 3".to_owned()]);
    assert_that!(seen.into_inner()).is_equal_to(vec![1, 2, 3]);
}

#[test]
fn discard_drops_the_matching_queued_ops_before_they_run() {
    let queue = Rc::new(Queue::default());
    let seen = RefCell::new(Vec::new());
    let inner = Rc::clone(&queue);
    let _: Result<(), String> = queue.run(
        [1],
        |op| {
            seen.borrow_mut().push(op);
            if op == 1 {
                let _: Result<(), String> = inner.run([2, 3], |_| Ok(()), ignore);
                inner.discard(|queued| *queued == 2);
            }
            Ok(())
        },
        ignore,
    );
    assert_that!(seen.into_inner()).is_equal_to(vec![1, 3]);
}

/// A spill that drops the error, for tests where no op fails.
fn ignore(_: String) {}

#[test]
fn run_after_a_panicking_op_runs_again() {
    let queue = Queue::default();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _: Result<(), String> = queue.run([1, 2], |_| panic!("boom"), ignore);
    }));
    assert_that!(panicked.is_err()).is_true();
    let seen = RefCell::new(Vec::new());
    let _: Result<(), String> = queue.run(
        [3],
        |op| {
            seen.borrow_mut().push(op);
            Ok(())
        },
        ignore,
    );
    // The op queued behind the panic is dropped with it: a later call starts afresh.
    assert_that!(seen.into_inner()).is_equal_to(vec![3]);
}
