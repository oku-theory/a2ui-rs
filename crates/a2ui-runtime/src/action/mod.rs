//! What a user gesture does: the [`Action`] a component holds, and the scope and gesture it fires in.
//!
//! [`Action::parse`] reads an action as the catalog schema shapes it. `run` steps through one:
//! an event resolves its `userMessage` then each `context` entry, a call at a time, before it
//! reports an action message; a function call runs its call. A step that waits for the agent
//! parks the run, which resumes when the call settles.

mod parse;
pub(crate) mod run;

use serde_json::{Map, Value};

use crate::pointer::Pointer;

/// An interaction handler a component holds.
///
/// The values it keeps are expressions, evaluated when the action fires. An event's context
/// entries are listed in document order: the order the JSON object lists them in.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Action {
    /// Reports an event to the agent.
    Event {
        /// The name the agent knows the event by.
        name: String,
        /// The expression of the human-readable message, when the event has one.
        user_message: Option<Value>,
        /// The context entries, each key with the expression of its value.
        context: Vec<(String, Value)>,
    },
    /// Runs a function, a local one or the agent's.
    Function(Map<String, Value>),
}

/// Where a component sits: the data its relative paths read, and the item it renders.
///
/// A component outside a collection template sits at the root, with no index.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct ActionScope {
    /// Where relative paths start.
    pub base: Pointer,
    /// The position of the template item the component renders, which `@index` reads.
    pub index: Option<usize>,
}

impl ActionScope {
    /// The scope of a component whose relative paths start at `base`, at position `index`.
    pub fn new(base: Pointer, index: Option<usize>) -> Self {
        Self { base, index }
    }
}

/// How an action was fired: by a user gesture or not, and what the renderer adds to its report.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct Gesture {
    /// Whether a user gesture, such as a click, fired the action.
    pub user_activation: bool,
    /// The renderer's `metadata.extensions`, each key a UAX #31 identifier.
    pub extensions: Option<Map<String, Value>>,
}

impl Gesture {
    /// A gesture a user made, with no extensions.
    pub fn user() -> Self {
        Self {
            user_activation: true,
            extensions: None,
        }
    }

    /// This gesture as a user made it.
    pub fn active(self) -> Self {
        Self {
            user_activation: true,
            ..self
        }
    }

    /// This gesture reporting `extensions` as the action's `metadata.extensions`.
    pub fn with_extensions(self, extensions: Map<String, Value>) -> Self {
        Self {
            extensions: Some(extensions),
            ..self
        }
    }
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod parse_tests;
