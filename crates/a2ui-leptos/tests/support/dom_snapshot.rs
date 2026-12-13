//! The rendered DOM as a `DomSnapshot`, for the accessibility checker in the browser.

use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{Element, Node};

use super::a11y::DomSnapshot;

/// The tree under `element`: lowercase tags, every attribute, each element's own text.
pub fn snapshot(element: &Element) -> DomSnapshot {
    let attributes = element.attributes();
    let mut node = DomSnapshot::new(&element.local_name());
    for index in 0..attributes.length() {
        if let Some(attribute) = attributes.item(index) {
            node.attributes.insert(attribute.name(), attribute.value());
        }
    }
    let children = element.child_nodes();
    for index in 0..children.length() {
        let Some(child) = children.item(index) else {
            continue;
        };
        match child.node_type() {
            Node::TEXT_NODE => node
                .text
                .push_str(&child.text_content().unwrap_or_default()),
            Node::ELEMENT_NODE => {
                if let Some(child) = child.dyn_ref::<Element>() {
                    node.children.push(snapshot(child));
                }
            }
            _ => {}
        }
    }
    node
}
