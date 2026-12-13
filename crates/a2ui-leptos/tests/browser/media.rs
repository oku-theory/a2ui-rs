//! Image, Video and AudioPlayer on a live page: media load only from admitted URLs, with no
//! autoplay, lazy images and no referrer, and a refused URL makes no request.

use a2ui_leptos::UrlPolicy;
use leptos::web_sys::Element;
use serde_json::{Value, json};
use speculoos::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

use crate::page::Mounted;

/// A Column holding node `n` of component `kind` with `props`.
async fn one(kind: &str, props: Value, policy: UrlPolicy) -> Mounted {
    let mut node = json!({"id": "n", "component": kind});
    if let (Some(node), Some(props)) = (node.as_object_mut(), props.as_object()) {
        node.extend(props.clone());
    }
    Mounted::with_policy(
        json!([{"id": "root", "component": "Column", "children": ["n"]}, node]),
        json!({"u": "https://example.com/a"}),
        policy,
    )
    .await
}

fn element(page: &Mounted, selector: &str) -> Option<Element> {
    page.node("n").query_selector(selector).unwrap()
}

/// The media element of each kind.
fn media_of(kind: &str) -> &'static str {
    match kind {
        "Image" => "img",
        "Video" => "video",
        _ => "audio",
    }
}

#[wasm_bindgen_test]
async fn media_admitted_url_is_the_source_of_each_kind() {
    for kind in ["Image", "Video", "AudioPlayer"] {
        let page = one(
            kind,
            json!({"url": "https://example.com/a"}),
            UrlPolicy::default(),
        )
        .await;

        let media = element(&page, media_of(kind)).unwrap();
        assert_that!(media.get_attribute("src"))
            .named(kind)
            .is_equal_to(Some("https://example.com/a".to_owned()));
        assert_that!(page.has(".a2ui-blocked"))
            .named(kind)
            .is_false();
        assert_that!(page.errors.borrow().clone())
            .named(kind)
            .is_empty();
    }
}

#[wasm_bindgen_test]
async fn media_refused_url_renders_the_hidden_blocked_marker_and_no_element() {
    for url in [
        "javascript:alert(1)",
        "data:text/html,<script>alert(1)</script>",
        " java\tscript:alert(1)",
    ] {
        for kind in ["Image", "Video", "AudioPlayer"] {
            let page = one(kind, json!({"url": url}), UrlPolicy::default()).await;

            assert_that!(element(&page, media_of(kind)))
                .named(kind)
                .is_none();
            assert_that!(page.has("[src]")).named(kind).is_false();
            let marker = element(&page, ".a2ui-blocked").unwrap();
            assert_that!(marker.get_attribute("data-state"))
                .is_equal_to(Some("blocked-url".to_owned()));
            assert_that!(marker.has_attribute("hidden")).is_true();
            assert_that!(page.node("n").get_attribute("data-state"))
                .is_equal_to(Some("resolved".to_owned()));
        }
    }
}

#[wasm_bindgen_test]
async fn media_bound_url_turning_hostile_swaps_to_the_marker_and_back() {
    let page = one(
        "Image",
        json!({"url": {"@path": "/u"}}),
        UrlPolicy::default(),
    )
    .await;
    let first = element(&page, "img").unwrap();

    page.send(
        json!({"version": "1.0", "updateDataModel": {"surfaceId": "s", "path": "/u",
        "value": "https://example.com/b"}}),
    )
    .await;
    let second = element(&page, "img").unwrap();
    assert_that!(second.get_attribute("src")).is_equal_to(Some("https://example.com/b".to_owned()));
    // An admitted URL changing to another keeps the element: only its source changes.
    assert_that!(second == first).is_true();

    page.send(
        json!({"version": "1.0", "updateDataModel": {"surfaceId": "s", "path": "/u",
        "value": "javascript:alert(1)"}}),
    )
    .await;
    assert_that!(element(&page, "img")).is_none();
    assert_that!(page.has(".a2ui-blocked")).is_true();

    page.send(
        json!({"version": "1.0", "updateDataModel": {"surfaceId": "s", "path": "/u",
        "value": "https://example.com/c"}}),
    )
    .await;
    assert_that!(element(&page, "img").unwrap().get_attribute("src"))
        .is_equal_to(Some("https://example.com/c".to_owned()));
    assert_that!(page.has(".a2ui-blocked")).is_false();
}

#[wasm_bindgen_test]
async fn media_url_the_page_cannot_parse_is_blocked() {
    // Its scheme reads as https, but the page's URL parser refuses it: no request is made.
    let page = one(
        "Image",
        json!({"url": "https://[::1"}),
        UrlPolicy::default(),
    )
    .await;

    assert_that!(element(&page, "img")).is_none();
    assert_that!(page.has(".a2ui-blocked")).is_true();
}

#[wasm_bindgen_test]
async fn media_empty_url_has_no_source_and_is_not_blocked() {
    let page = one("Image", json!({"url": ""}), UrlPolicy::default()).await;

    let img = element(&page, "img").unwrap();
    assert_that!(img.has_attribute("src")).is_false();
    assert_that!(page.has(".a2ui-blocked")).is_false();
}

#[wasm_bindgen_test]
async fn image_is_lazy_with_no_referrer_and_named_by_its_description() {
    a2ui_leptos::inject_structural_css(None).unwrap();
    let page = one(
        "Image",
        json!({"url": "https://example.com/a", "description": "<b>Hero</b>", "fit": "cover",
            "variant": "avatar"}),
        UrlPolicy::default(),
    )
    .await;

    let img = element(&page, "img").unwrap();
    assert_that!(img.get_attribute("loading")).is_equal_to(Some("lazy".to_owned()));
    assert_that!(img.get_attribute("decoding")).is_equal_to(Some("async".to_owned()));
    assert_that!(img.get_attribute("referrerpolicy")).is_equal_to(Some("no-referrer".to_owned()));
    assert_that!(img.get_attribute("alt")).is_equal_to(Some("<b>Hero</b>".to_owned()));
    assert_that!(page.has("b")).is_false();
    assert_that!(img.get_attribute("data-fit")).is_equal_to(Some("cover".to_owned()));
    assert_that!(crate::page::computed(&img, "object-fit")).is_equal_to("cover".to_owned());
    assert_that!(page.node("n").get_attribute("data-variant"))
        .is_equal_to(Some("avatar".to_owned()));
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn image_without_a_description_is_decorative_with_default_tokens() {
    let page = one(
        "Image",
        json!({"url": "https://example.com/a"}),
        UrlPolicy::default(),
    )
    .await;

    let img = element(&page, "img").unwrap();
    assert_that!(img.get_attribute("alt")).is_equal_to(Some(String::new()));
    assert_that!(img.get_attribute("data-fit")).is_equal_to(Some("fill".to_owned()));
    assert_that!(page.node("n").get_attribute("data-variant"))
        .is_equal_to(Some("mediumFeature".to_owned()));
    assert_that!(page.node("n").has_attribute("role")).is_false();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn image_tokens_outside_the_catalog_are_refused_before_rendering() {
    let page = one(
        "Image",
        json!({"url": "https://example.com/a", "fit": "<x>", "variant": "\" onload=x"}),
        UrlPolicy::default(),
    )
    .await;

    assert_that!(page.has("[data-node=\"n\"]")).is_false();
    assert_that!(page.has("[onload]")).is_false();
    assert_that!(page.errors.borrow().clone()).is_not_empty();
}

#[wasm_bindgen_test]
async fn video_and_audio_have_controls_and_never_autoplay() {
    let page = one(
        "Video",
        json!({"url": "https://example.com/v.mp4", "posterUrl": "https://example.com/p.png"}),
        UrlPolicy::default(),
    )
    .await;
    let video = element(&page, "video").unwrap();
    assert_that!(video.has_attribute("controls")).is_true();
    assert_that!(video.has_attribute("autoplay")).is_false();
    assert_that!(video.get_attribute("poster"))
        .is_equal_to(Some("https://example.com/p.png".to_owned()));

    let page = one(
        "AudioPlayer",
        json!({"url": "https://example.com/a.mp3", "description": "Episode <i>1</i>"}),
        UrlPolicy::default(),
    )
    .await;
    let audio = element(&page, "audio").unwrap();
    assert_that!(audio.has_attribute("controls")).is_true();
    assert_that!(audio.has_attribute("autoplay")).is_false();
    assert_that!(page.node("n").tag_name()).is_equal_to("FIGURE".to_owned());
    assert_that!(element(&page, "figcaption").unwrap().text_content())
        .is_equal_to(Some("Episode <i>1</i>".to_owned()));
    assert_that!(page.has("i")).is_false();
    page.assert_accessible();
}

#[wasm_bindgen_test]
async fn video_refused_poster_is_omitted_and_the_video_stays() {
    let page = one(
        "Video",
        json!({"url": "https://example.com/v.mp4", "posterUrl": "javascript:alert(1)"}),
        UrlPolicy::default(),
    )
    .await;

    let video = element(&page, "video").unwrap();
    assert_that!(video.has_attribute("poster")).is_false();
    assert_that!(video.get_attribute("src"))
        .is_equal_to(Some("https://example.com/v.mp4".to_owned()));
}

#[wasm_bindgen_test]
async fn media_host_narrowed_policy_blocks_what_it_refuses() {
    let policy = UrlPolicy::narrowed(|url| url.starts_with("https://cdn.example.com/"));
    let allowed = one(
        "Image",
        json!({"url": "https://cdn.example.com/a.png"}),
        policy.clone(),
    )
    .await;
    let refused = one(
        "Image",
        json!({"url": "https://tracker.example.net/p.gif"}),
        policy,
    )
    .await;

    assert_that!(element(&allowed, "img").unwrap().get_attribute("src"))
        .is_equal_to(Some("https://cdn.example.com/a.png".to_owned()));
    assert_that!(element(&refused, "img")).is_none();
    assert_that!(refused.has(".a2ui-blocked")).is_true();
}

#[wasm_bindgen_test]
async fn media_labelled_wrapper_is_a_named_group() {
    let page = one(
        "Video",
        json!({"url": "https://example.com/v.mp4", "accessibility": {"label": "Intro"}}),
        UrlPolicy::default(),
    )
    .await;

    assert_that!(page.node("n").get_attribute("role")).is_equal_to(Some("group".to_owned()));
    assert_that!(page.node("n").get_attribute("aria-label")).is_equal_to(Some("Intro".to_owned()));
    page.assert_accessible();
}
