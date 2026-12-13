//! The renderers of component types, by the type's name.

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use leptos::prelude::AnyView;

use crate::error::Error;
use crate::frame::NodeCtx;

/// Renders one resolved node: called once per node, so its element lives as long as the node.
///
/// The view reads the node's data through the [`NodeCtx`] inside reactive closures, so a later
/// update changes the DOM in place. It should be one element: the host puts the node's
/// `data-node`, `data-component` and `data-state` attributes on each top-level element.
pub type RenderFn = dyn Fn(&NodeCtx) -> Result<AnyView, Error>;

/// The renderers a host knows, keyed by component type name.
///
/// A resolved node whose type has no renderer shows the hidden `render-error` fallback and is
/// reported to `on_error` as [`ErrorKind::NoRenderer`](crate::ErrorKind::NoRenderer). A type
/// name is shared by every catalog the host loads: a custom catalog's types get renderers here
/// as the basic catalog's do.
#[derive(Clone, Default)]
pub struct RendererRegistry {
    renderers: HashMap<String, Rc<RenderFn>>,
}

impl fmt::Debug for RendererRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut kinds: Vec<&str> = self.renderers.keys().map(String::as_str).collect();
        kinds.sort_unstable();
        f.debug_struct("RendererRegistry")
            .field("kinds", &kinds)
            .finish()
    }
}

impl RendererRegistry {
    /// A registry with no renderer.
    pub fn new() -> Self {
        Self::default()
    }

    /// A registry with the renderers of the basic catalog's components.
    pub fn basic() -> Self {
        use crate::components::{button, choice, field, layout, list, media, modal, tabs, text};
        Self::new()
            .with("Text", text::render)
            .with("Row", layout::row)
            .with("Column", layout::column)
            .with("Card", layout::card)
            .with("Divider", layout::divider)
            .with("List", list::render)
            .with("TextField", field::text_field)
            .with("Slider", field::slider)
            .with("DateTimeInput", field::date_time)
            .with("CheckBox", choice::check_box)
            .with("ChoicePicker", choice::choice_picker)
            .with("Button", button::render)
            .with("Tabs", tabs::render)
            .with("Modal", modal::render)
            .with("Image", media::image)
            .with("Video", media::video)
            .with("AudioPlayer", media::audio_player)
            .with("Icon", media::icon)
    }

    /// Renders nodes of type `kind` with `render`, replacing the renderer it had.
    pub fn register(
        &mut self,
        kind: impl Into<String>,
        render: impl Fn(&NodeCtx) -> Result<AnyView, Error> + 'static,
    ) -> &mut Self {
        self.renderers.insert(kind.into(), Rc::new(render));
        self
    }

    /// The registry, with `render` registered for `kind` as [`RendererRegistry::register`] does.
    #[must_use]
    pub fn with(
        mut self,
        kind: impl Into<String>,
        render: impl Fn(&NodeCtx) -> Result<AnyView, Error> + 'static,
    ) -> Self {
        self.register(kind, render);
        self
    }

    /// Whether nodes of type `kind` have a renderer.
    pub fn contains(&self, kind: &str) -> bool {
        self.renderers.contains_key(kind)
    }

    /// The renderer of type `kind`.
    pub(crate) fn renderer(&self, kind: &str) -> Option<Rc<RenderFn>> {
        self.renderers.get(kind).cloned()
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
