//! Messages a renderer sends an agent.

use serde_json::{Map, Value, json};

use crate::error::{Error, ErrorCode};

/// What a renderer reports of a user action: the body of an `action` message.
///
/// It is deliberately not `non_exhaustive`: the schema fixes its fields, and hosts and tests
/// build one with a struct literal.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionMessage {
    /// The action's name, from the component's `action.event.name`.
    pub name: String,
    /// A human-readable description of the action, with its bindings resolved.
    pub user_message: Option<String>,
    /// The surface the action came from.
    pub surface_id: String,
    /// The component that triggered the action.
    pub source_component_id: String,
    /// When the action happened, as an ISO 8601 timestamp.
    pub timestamp: String,
    /// The action's context, with its bindings resolved.
    pub context: Map<String, Value>,
    /// The renderer's metadata extensions, sent as `metadata.extensions`.
    pub extensions: Option<Map<String, Value>>,
}

/// One message a renderer sends an agent.
#[derive(Debug, Clone, PartialEq)]
pub struct RendererMessage {
    value: Value,
}

impl RendererMessage {
    /// The `error` message reporting `error` to the agent.
    ///
    /// Its body follows the branch of `renderer_to_agent.json` for the error's code: a
    /// validation error always names `surfaceId` and `path` (empty when unknown); any other
    /// names `functionCallId`, else `surfaceId`, else an empty `surfaceId`: an error that answers
    /// a call is the call's, as upstream's `agent_function_action_failure_reports_expression_error`
    /// checks.
    pub fn error(error: &Error) -> Self {
        let code = error.code();
        let mut body = Map::new();
        body.insert("code".to_owned(), json!(code.as_str()));
        body.insert("message".to_owned(), json!(error.to_string()));
        match code {
            ErrorCode::ValidationFailed
            | ErrorCode::UnallowedParent
            | ErrorCode::UnallowedChild => {
                body.insert(
                    "surfaceId".to_owned(),
                    json!(error.surface_id().unwrap_or("")),
                );
                body.insert("path".to_owned(), json!(error.path().unwrap_or("")));
            }
            ErrorCode::DataError
            | ErrorCode::ExpressionError
            | ErrorCode::CatalogError
            | ErrorCode::InvalidFunctionCall
            | ErrorCode::RecursionLimitExceeded
            | ErrorCode::IntegrityError
            | ErrorCode::CatalogNotFound
            | ErrorCode::ExecutionError
            | ErrorCode::InvalidAction
            | ErrorCode::UnknownComponentType => {
                match (error.function_call_id(), error.surface_id()) {
                    (Some(call), _) => body.insert("functionCallId".to_owned(), json!(call)),
                    (None, Some(surface)) => body.insert("surfaceId".to_owned(), json!(surface)),
                    (None, None) => body.insert("surfaceId".to_owned(), json!("")),
                };
            }
        }
        Self {
            value: json!({"version": "1.0", "error": body}),
        }
    }

    /// The `action` message reporting `action` to the agent.
    pub fn action(action: &ActionMessage) -> Self {
        let mut body = Map::new();
        body.insert("name".to_owned(), json!(action.name));
        if let Some(text) = &action.user_message {
            body.insert("userMessage".to_owned(), json!(text));
        }
        body.insert("surfaceId".to_owned(), json!(action.surface_id));
        body.insert(
            "sourceComponentId".to_owned(),
            json!(action.source_component_id),
        );
        body.insert("timestamp".to_owned(), json!(action.timestamp));
        body.insert("context".to_owned(), Value::Object(action.context.clone()));
        if let Some(extensions) = &action.extensions {
            body.insert("metadata".to_owned(), json!({"extensions": extensions}));
        }
        Self {
            value: json!({"version": "1.0", "action": body}),
        }
    }

    /// The `callAgentFunction` message asking the agent to run `call` for `surface_id`.
    ///
    /// The agent must copy `function_call_id` into its answer.
    pub fn call_agent_function(
        surface_id: &str,
        function_call_id: &str,
        call: &Map<String, Value>,
    ) -> Self {
        Self {
            value: json!({"version": "1.0", "callAgentFunction": {
                "surfaceId": surface_id,
                "functionCallId": function_call_id,
                "callFunction": call,
            }}),
        }
    }

    /// The `rendererFunctionResponse` message answering the agent's call `function_call_id`.
    ///
    /// An `Err` is a `(code, message)` pair, sent as the response's `error` instead of a `value`.
    pub fn renderer_function_response(
        function_call_id: &str,
        result: Result<Value, (&str, &str)>,
    ) -> Self {
        let body = match result {
            Ok(value) => json!({"functionCallId": function_call_id, "value": value}),
            Err((code, message)) => json!({"functionCallId": function_call_id,
                "error": {"code": code, "message": message}}),
        };
        Self {
            value: json!({"version": "1.0", "rendererFunctionResponse": body}),
        }
    }

    /// The message as wire JSON.
    pub fn to_json(&self) -> Value {
        self.value.clone()
    }
}

#[cfg(test)]
#[path = "renderer_tests.rs"]
mod tests;
