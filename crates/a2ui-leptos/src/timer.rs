//! The host's one timer: a browser `setTimeout`, or none when built natively.

use crate::error::Error;

/// One cancellable timer: setting it again replaces what it held.
pub(crate) trait Timer {
    /// Runs `fire` after `delay_ms`, cancelling what the timer held.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::Timer`](crate::ErrorKind::Timer) when the platform refuses the timer.
    fn set(&self, delay_ms: u32, fire: Box<dyn FnOnce()>) -> Result<(), Error>;

    /// Cancels what the timer held, if anything.
    fn clear(&self);
}

/// The browser's `setTimeout`, holding at most one handle.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, Default)]
pub(crate) struct BrowserTimer {
    handle: std::cell::Cell<Option<leptos::prelude::TimeoutHandle>>,
}

#[cfg(target_arch = "wasm32")]
impl Timer for BrowserTimer {
    fn set(&self, delay_ms: u32, fire: Box<dyn FnOnce()>) -> Result<(), Error> {
        self.clear();
        let delay = std::time::Duration::from_millis(u64::from(delay_ms));
        let handle = leptos::prelude::set_timeout_with_handle(fire, delay)
            .map_err(|_| Error::from(crate::error::TimerSnafu.build()))?;
        self.handle.set(Some(handle));
        Ok(())
    }

    fn clear(&self) {
        if let Some(handle) = self.handle.take() {
            handle.clear();
        }
    }
}

/// No timer: built natively, the host expires calls only on its own calls.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Default)]
pub(crate) struct NoTimer;

#[cfg(not(target_arch = "wasm32"))]
impl Timer for NoTimer {
    fn set(&self, _delay_ms: u32, _fire: Box<dyn FnOnce()>) -> Result<(), Error> {
        Ok(())
    }

    fn clear(&self) {}
}
