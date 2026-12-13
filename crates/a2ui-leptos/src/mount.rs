//! Mounting a surface: its view in the page and the handle that unmounts it.

use std::fmt;
use std::rc::{Rc, Weak};

use a2ui_runtime::NodeId;
use leptos::prelude::{Dispose, RwSignal, WithValue};
use snafu::ensure;

use super::{Host, Inner, Op};
use crate::error::{AlreadyMountedSnafu, Error};

/// A mounted surface; dropping it unmounts the surface.
///
/// Unmounting removes the surface's view from the page, then destroys its nodes
/// (`dispose_surface`) and cancels its calls in flight (`cancel_surface_calls`). After the host
/// is dropped, dropping it only removes the view.
#[must_use = "dropping the handle unmounts the surface at once"]
pub struct UnmountHandle {
    inner: Weak<Inner>,
    surface: String,
    #[cfg(target_arch = "wasm32")]
    view: Option<Mounted>,
}

/// A surface's view in the page; dropping it removes the view.
#[cfg(target_arch = "wasm32")]
type Mounted = leptos::mount::UnmountHandle<leptos::tachys::view::any_view::AnyViewState>;

impl fmt::Debug for UnmountHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UnmountHandle")
            .field("host", &(self.inner.strong_count() > 0))
            .finish_non_exhaustive()
    }
}

impl Host {
    /// Mounts surface `surface`, created already or not, as the last child of `parent`;
    /// dropping the handle unmounts it.
    ///
    /// The view follows the surface's root: it shows nothing until the surface has one, and a
    /// renderer or fallback per node, as [`RendererRegistry`] describes.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::AlreadyMounted`](crate::ErrorKind::AlreadyMounted) while an earlier handle of
    /// `surface` is alive. A handle dropped while the host is busy frees `surface` at once.
    #[cfg(target_arch = "wasm32")]
    pub fn mount_surface(
        &self,
        surface: &str,
        parent: &leptos::web_sys::HtmlElement,
    ) -> Result<UnmountHandle, Error> {
        let (mut handle, root) = self.reserve(surface)?;
        let data = crate::frame::FrameData {
            inner: Rc::downgrade(&self.inner),
            index: crate::frame::next_mount_index(),
            surface: surface.to_owned(),
        };
        handle.view = Some(leptos::mount::mount_to(parent.clone(), move || {
            crate::frame::surface_view(data, root)
        }));
        Ok(handle)
    }

    /// Marks `surface` mounted and gives it a root signal: the mount, without a view.
    #[cfg_attr(
        not(any(test, target_arch = "wasm32")),
        expect(
            dead_code,
            reason = "natively only the tests mount; the browser's mount reserves"
        )
    )]
    pub(crate) fn reserve(
        &self,
        surface: &str,
    ) -> Result<(UnmountHandle, RwSignal<Option<NodeId>>), Error> {
        let added = self.inner.mounted.borrow_mut().insert(surface.to_owned());
        ensure!(added, AlreadyMountedSnafu);
        // An earlier handle dropped during this drain queued an unmount that has not run: the
        // surface is mounted again, so its nodes and calls stay.
        self.inner
            .queue
            .discard(|op| matches!(op, Op::Unmount(queued) if queued == surface));
        let current = self
            .inner
            .processor
            .try_with_value(|processor| processor.root(surface))
            .flatten();
        let root = self.inner.owner.with(|| RwSignal::new(current));
        if let Some(stale) = self
            .inner
            .roots
            .borrow_mut()
            .insert(surface.to_owned(), root)
        {
            stale.dispose();
        }
        let handle = UnmountHandle {
            inner: Rc::downgrade(&self.inner),
            surface: surface.to_owned(),
            #[cfg(target_arch = "wasm32")]
            view: None,
        };
        Ok((handle, root))
    }
}

impl Drop for UnmountHandle {
    fn drop(&mut self) {
        #[cfg(target_arch = "wasm32")]
        drop(self.view.take());
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        if let Some(root) = inner.roots.borrow_mut().remove(&self.surface) {
            root.dispose();
        }
        inner.mounted.borrow_mut().remove(&self.surface);
        if let Err(error) = inner.run([Op::Unmount(std::mem::take(&mut self.surface))]) {
            inner.report_host(error);
        }
    }
}

#[cfg(test)]
#[path = "mount_tests.rs"]
mod tests;
