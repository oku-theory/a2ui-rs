//! Rendering a surface to an HTML string, without a page.

use std::rc::Rc;

use any_spawner::{CustomExecutor, Executor, PinnedFuture, PinnedLocalFuture};
use leptos::prelude::{Owner, RwSignal, WithValue};
use leptos::tachys::view::RenderHtml;

use super::Host;
use crate::frame::{FrameData, next_mount_index, surface_view};

impl Host {
    /// Renders surface `surface` to the HTML string a mount would show.
    ///
    /// The string is a snapshot. It is the empty surface element until the surface has a root;
    /// each node then renders through its registered renderer, or its fallback, as in a mount.
    /// Leptos's hydration markers are left out: this crate does not hydrate.
    ///
    /// Effects do not run, so what a component does only in a page (focusing, opening a dialog, a
    /// Slider's `aria-valuetext`) is absent. The surface stays as it is, mounted or not, and the
    /// view's reactive reads are disposed once the string is built. Each render takes a fresh
    /// mount index, as a mount does, so the ids of two renders never collide on one page.
    ///
    /// Leptos spawns a view's effects on its task executor, which is process-wide and set once.
    /// When the process has none, the first render installs one that drops every task, and a
    /// later `any_spawner::Executor::init_*` call then fails: a program that runs its own
    /// executor initializes it before its first render.
    pub fn render_surface_to_html(&self, surface: &str) -> String {
        let root = self
            .inner
            .processor
            .try_with_value(|processor| processor.root(surface))
            .flatten();
        let data = FrameData {
            inner: Rc::downgrade(&self.inner),
            index: next_mount_index(),
            surface: surface.to_owned(),
        };
        // A view's effects spawn on Leptos's executor even when they will never run.
        // `Err` means an executor is already set: the effects go to it and never run either.
        let _installed = Executor::init_custom_executor(Inert);
        // The host's owner holds its children weakly: dropping `owner` disposes the view, unwinding too.
        let owner = self.inner.owner.with(Owner::new);
        let html = owner.with(|| surface_view(data, RwSignal::new(root)).to_html());
        // Text and attribute values escape `<`, so every `<!>` is a marker, never content.
        html.replace(HYDRATION_MARKER, "")
    }
}

/// The comment Leptos writes between adjacent text nodes and as an empty view's placeholder.
const HYDRATION_MARKER: &str = "<!>";

/// An executor that drops every task: a render's effects have no page to act on.
struct Inert;

impl CustomExecutor for Inert {
    fn spawn(&self, _task: PinnedFuture<()>) {}

    fn spawn_local(&self, _task: PinnedLocalFuture<()>) {}

    fn poll_local(&self) {}
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
