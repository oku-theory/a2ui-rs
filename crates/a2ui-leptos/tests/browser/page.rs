//! A surface mounted on a live page for one browser test, and the helpers its tests read it by.

use std::cell::RefCell;
use std::rc::Rc;

use a2ui_leptos::{Host, RendererRegistry, UnmountHandle};
use a2ui_runtime::{AgentMessage, MessageLimits};
use leptos::prelude::document;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, HtmlElement};
use serde_json::{Value, json};
use speculoos::prelude::*;

use crate::support::a11y::{AxeRule, a11y_check};
use crate::support::dom_snapshot::snapshot;

const RULES: [AxeRule; 4] = [
    AxeRule::ButtonName,
    AxeRule::AriaValidAttrValue,
    AxeRule::AriaAllowedAttr,
    AxeRule::AriaHiddenFocus,
];

/// A surface `s` of the basic catalog, mounted with the basic renderers in a fresh element.
pub(crate) struct Mounted {
    pub(crate) host: Host,
    /// What the host reported, each error's debug form.
    pub(crate) errors: Rc<RefCell<Vec<String>>>,
    pub(crate) parent: HtmlElement,
    _handle: UnmountHandle,
}

impl Mounted {
    /// `components` and `data` on a new surface, rendered.
    pub(crate) async fn new(components: Value, data: Value) -> Self {
        let errors = Rc::new(RefCell::new(Vec::new()));
        let reported = Rc::clone(&errors);
        let host = Host::builder(a2ui_catalog_basic::fresh_catalog().unwrap())
            .registry(RendererRegistry::basic())
            .on_outbound(|_| {})
            .on_error(move |error| reported.borrow_mut().push(format!("{error:?}")))
            .build()
            .unwrap();
        let parent = document()
            .create_element("div")
            .unwrap()
            .unchecked_into::<HtmlElement>();
        document().body().unwrap().append_child(&parent).unwrap();
        let handle = host.mount_surface("s", &parent).unwrap();
        let mounted = Self {
            host,
            errors,
            parent,
            _handle: handle,
        };
        mounted
            .send(json!({"version": "1.0", "createSurface": {
                "surfaceId": "s", "catalogId": a2ui_catalog_basic::CATALOG_ID,
                "dataModel": data, "components": components}}))
            .await;
        mounted
    }

    /// Hands `message` to the host, then lets the render effects run.
    pub(crate) async fn send(&self, message: Value) {
        let message = AgentMessage::from_json(&message, &MessageLimits::default()).unwrap();
        self.host.handle(message).unwrap();
        leptos::task::tick().await;
    }

    /// The element of node `id`.
    pub(crate) fn node(&self, id: &str) -> Element {
        self.parent
            .query_selector(&format!("[data-node=\"{id}\"]"))
            .unwrap()
            .unwrap_or_else(|| panic!("no node `{id}` in {}", self.parent.outer_html()))
    }

    /// Whether the mount holds an element matching `selector`.
    pub(crate) fn has(&self, selector: &str) -> bool {
        self.parent.query_selector(selector).unwrap().is_some()
    }

    pub(crate) fn assert_accessible(&self) {
        assert_that!(a11y_check(&snapshot(&self.parent), &RULES)).is_empty();
    }
}

impl Drop for Mounted {
    fn drop(&mut self) {
        self.parent.remove();
    }
}

/// The computed value of CSS property `name` on `element`.
pub(crate) fn computed(element: &Element, name: &str) -> String {
    leptos::web_sys::window()
        .unwrap()
        .get_computed_style(element)
        .unwrap()
        .unwrap()
        .get_property_value(name)
        .unwrap()
}

pub(crate) fn text(id: &str, text: Value) -> Value {
    json!({"id": id, "component": "Text", "text": text})
}
