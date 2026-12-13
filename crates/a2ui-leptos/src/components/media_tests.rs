use a2ui_runtime::Prop;
use rstest::rstest;
use serde_json::json;
use speculoos::prelude::*;

use super::shape;
use crate::icons;

fn svg_path(path: serde_json::Value) -> Option<Prop> {
    Some(Prop::Object(vec![(
        "svgPath".to_owned(),
        Prop::Plain(path),
    )]))
}

#[test]
fn shape_of_a_catalog_name_is_its_table_glyph() {
    let (_, check) = icons::glyph("check").expect("check is in the table");

    assert_that!(shape(Some(Prop::Plain(json!("check")))))
        .is_equal_to(Some((Some("check"), check.to_owned())));
}

#[rstest]
#[case::unknown(Some(Prop::Plain(json!("rocket"))))]
#[case::hostile(Some(Prop::Plain(json!("<svg onload=alert(1)>"))))]
#[case::not_a_string(Some(Prop::Plain(json!(3))))]
#[case::unresolved_binding(Some(Prop::Object(vec![("@path".to_owned(), Prop::Plain(json!("/n")))])))]
#[case::malformed_path(svg_path(json!("M0 0\"/><script>alert(1)</script>")))]
#[case::path_not_a_string(svg_path(json!(1)))]
#[case::absent(None)]
fn shape_of_anything_else_is_none(#[case] name: Option<Prop>) {
    assert_that!(shape(name)).is_none();
}

#[test]
fn shape_of_a_valid_svg_path_is_the_agent_s_path_with_no_name() {
    assert_that!(shape(svg_path(json!("M0 0L1 1z"))))
        .is_equal_to(Some((None, "M0 0L1 1z".to_owned())));
}
