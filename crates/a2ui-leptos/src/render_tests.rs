use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use leptos::prelude::{ElementChild, IntoAny, Owner, on_cleanup};
use speculoos::prelude::*;

use super::super::tests::{Rig, message};
use crate::test_support::{create, drop_b};

#[test]
fn render_surface_to_html_created_surface_renders_its_components() {
    let rig = Rig::with_registry(crate::RendererRegistry::basic());
    rig.host.handle(message(create())).unwrap();

    let html = rig.host.render_surface_to_html("s");

    assert_that!(html).is_equal_to(
        concat!(
            r#"<div class="a2ui-surface">"#,
            r#"<div data-justify="start" data-align="stretch" data-node="root" data-component="Column" data-state="resolved" class="a2ui-column">"#,
            r#"<div data-variant="body" data-node="a" data-component="Text" data-state="resolved" class="a2ui-text"><p>A</p></div>"#,
            r#"<div data-variant="body" data-node="b" data-component="Text" data-state="resolved" class="a2ui-text"><p>B</p></div>"#,
            "</div></div>",
        )
        .to_owned(),
    );
}

#[test]
fn render_surface_to_html_unknown_surface_renders_an_empty_surface() {
    let rig = Rig::new(None);

    let html = rig.host.render_surface_to_html("absent");

    assert_that!(html).is_equal_to(r#"<div class="a2ui-surface"></div>"#.to_owned());
}

#[test]
fn render_surface_to_html_leaves_the_surface_live_for_later_updates() {
    let rig = Rig::with_registry(crate::RendererRegistry::basic());
    rig.host.handle(message(create())).unwrap();
    let _ = rig.host.render_surface_to_html("s");

    rig.host.handle(message(drop_b())).unwrap();

    let html = rig.host.render_surface_to_html("s");
    assert_that!(html.contains(r#"data-component="Divider""#)).is_true();
    assert_that!(html.contains("<p>B</p>")).is_false();
}

#[test]
fn render_surface_to_html_does_not_mount_the_surface() {
    let rig = Rig::new(None);
    rig.host.handle(message(create())).unwrap();
    let _ = rig.host.render_surface_to_html("s");

    assert_that!(rig.host.reserve("s").map(|_| ())).is_ok();
}

#[test]
fn render_surface_to_html_custom_renderer_renders_its_view() {
    let mut registry = crate::RendererRegistry::basic();
    registry.register("Text", |_| {
        Ok(leptos::html::em().child("custom").into_any())
    });
    let rig = Rig::with_registry(registry);
    rig.host.handle(message(create())).unwrap();

    let html = rig.host.render_surface_to_html("s");

    assert_that!(html.matches("<em").count()).is_equal_to(2);
    assert_that!(html.contains(">custom</em>")).is_true();
}

/// A Slider and a Modal each create an effect: rendering them needs no executor of the caller's.
#[test]
fn render_surface_to_html_components_with_effects_render_without_an_executor() {
    let rig = Rig::with_registry(crate::RendererRegistry::basic());
    rig.host
        .handle(message(serde_json::json!({"version": "1.0", "createSurface": {
            "surfaceId": "s", "catalogId": a2ui_catalog_basic::CATALOG_ID,
            "components": [
                {"id": "root", "component": "Column", "children": ["level", "dialog"]},
                {"id": "level", "component": "Slider", "label": "Level", "min": 0, "max": 10, "value": 3},
                {"id": "dialog", "component": "Modal", "trigger": "open", "content": "body"},
                {"id": "open", "component": "Text", "text": "Open"},
                {"id": "body", "component": "Text", "text": "Body"}
            ]
        }})))
        .unwrap();

    let html = rig.host.render_surface_to_html("s");

    assert_that!(html.as_str()).contains(r#">Level</label><input id="#);
    assert_that!(html.as_str()).contains(r#" type="range" min="0" max="10" step="any">"#);
    assert_that!(html.as_str())
        .contains(r#"<span class="a2ui-modal-trigger"><div data-variant="body" data-node="open""#);
    assert_that!(html.as_str()).contains("<p>Open</p></div></span><dialog");
}

#[test]
fn render_surface_to_html_twice_takes_distinct_mount_indexes() {
    let rig = Rig::with_registry(crate::RendererRegistry::basic());
    rig.host
        .handle(message(serde_json::json!({"version": "1.0", "createSurface": {
            "surfaceId": "s", "catalogId": a2ui_catalog_basic::CATALOG_ID,
            "components": [
                {"id": "root", "component": "Slider", "label": "Level", "min": 0, "max": 10, "value": 3}
            ]
        }})))
        .unwrap();

    let first = rig.host.render_surface_to_html("s");
    let second = rig.host.render_surface_to_html("s");

    assert_that!(first.contains(r#"id="a2ui-"#)).is_true();
    assert_that!(first).is_not_equal_to(second.clone());
}

/// The render's own owner, the host owner's child, is disposed: a renderer's nested owners are not enough.
#[test]
fn render_surface_to_html_disposes_its_owner_once_built() {
    let disposed = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&disposed);
    let host_owner = Rc::new(RefCell::new(None::<Owner>));
    let parent = Rc::clone(&host_owner);
    let mut registry = crate::RendererRegistry::basic();
    registry.register("Text", move |_| {
        let mut owner = Owner::current();
        while let Some(current) = owner {
            if current.parent() == *parent.borrow() {
                let flag = Arc::clone(&flag);
                current.with(|| on_cleanup(move || flag.store(true, Ordering::SeqCst)));
                break;
            }
            owner = current.parent();
        }
        Ok(leptos::html::em().child("custom").into_any())
    });
    let rig = Rig::with_registry(registry);
    *host_owner.borrow_mut() = Some(rig.host.inner.owner.clone());
    rig.host.handle(message(create())).unwrap();

    let _ = rig.host.render_surface_to_html("s");

    assert_that!(disposed.load(Ordering::SeqCst)).is_true();
}

#[test]
fn render_surface_to_html_adjacent_text_has_no_hydration_marker() {
    let mut registry = crate::RendererRegistry::basic();
    registry.register("Text", |_| {
        Ok(leptos::html::em().child(("a", "b")).into_any())
    });
    let rig = Rig::with_registry(registry);
    rig.host.handle(message(create())).unwrap();

    let html = rig.host.render_surface_to_html("s");

    assert_that!(html.as_str()).contains(">ab</em>");
    assert_that!(html.contains("<!>")).is_false();
}
