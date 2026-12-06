use speculoos::prelude::*;

use super::*;

#[test]
fn next_never_repeats_an_id() {
    let mut ids = NodeIds::default();
    let first = ids.next();
    let second = ids.next();
    assert_that!(first).is_not_equal_to(second);
    assert_that!(first.get()).is_less_than(second.get());
}
