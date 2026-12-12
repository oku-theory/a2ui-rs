use a2ui_runtime::{Accessibility, Live};
use speculoos::prelude::*;

use super::{description, hidden, label, live};

fn with(edit: impl FnOnce(&mut Accessibility)) -> Accessibility {
    let mut accessibility = Accessibility::default();
    edit(&mut accessibility);
    accessibility
}

#[test]
fn mapping_none_sets_nothing() {
    for accessibility in [None, Some(&Accessibility::default())] {
        assert_that!(label(accessibility)).is_none();
        assert_that!(description(accessibility)).is_none();
        assert_that!(live(accessibility)).is_none();
        assert_that!(hidden(accessibility)).is_false();
    }
}

#[test]
fn label_is_the_accessibility_label() {
    let accessibility = with(|a| a.label = Some("Critical Alert".to_owned()));

    assert_that!(label(Some(&accessibility))).is_equal_to(Some("Critical Alert".to_owned()));
}

#[test]
fn description_is_the_accessibility_description() {
    let accessibility = with(|a| a.description = Some("More".to_owned()));

    assert_that!(description(Some(&accessibility))).is_equal_to(Some("More".to_owned()));
}

#[test]
fn description_empty_is_none() {
    let accessibility = with(|a| a.description = Some(String::new()));

    assert_that!(description(Some(&accessibility))).is_none();
}

#[test]
fn live_politeness_maps_and_off_is_none() {
    assert_that!(live(Some(&with(|a| a.live = Live::Polite)))).is_equal_to(Some("polite"));
    assert_that!(live(Some(&with(|a| a.live = Live::Assertive)))).is_equal_to(Some("assertive"));
    assert_that!(live(Some(&with(|a| a.live = Live::Off)))).is_none();
}

#[test]
fn hidden_only_an_explicit_true_hides() {
    assert_that!(hidden(Some(&with(|a| a.hidden = Some(true))))).is_true();
    assert_that!(hidden(Some(&with(|a| a.hidden = Some(false))))).is_false();
    assert_that!(hidden(Some(&with(|a| a.hidden = None)))).is_false();
}

#[test]
fn description_of_a_hidden_node_is_none_and_its_label_stays() {
    let accessibility = with(|a| {
        a.hidden = Some(true);
        a.description = Some("More".to_owned());
        a.label = Some("L".to_owned());
    });

    assert_that!(description(Some(&accessibility))).is_none();
    assert_that!(label(Some(&accessibility))).is_equal_to(Some("L".to_owned()));
}
