//! Data model writes from a function: recorded for the host, allowed in actions only.

use serde_json::Value;

use super::Frame;
use crate::context::resolve_path;
use crate::error::{Error, EvalFailure};
use crate::function::WriteSink;

impl WriteSink for Frame<'_> {
    fn set(&self, path: &str, value: Value) -> Result<(), Error> {
        if !self.scope.is_imperative() {
            return Err(EvalFailure::WriteInBinding.into());
        }
        let pointer = resolve_path(path, self.scope.base())?;
        self.writes.borrow_mut().push((pointer, value));
        Ok(())
    }
}
