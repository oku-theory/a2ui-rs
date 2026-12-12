//! The runner for each conformance action.

mod actions;
mod catalog_checks;
mod catalog_input;
mod catalogs;
mod common_type;
mod data_model;
mod derive;
mod expression;
mod from_json;
pub mod functions;
pub mod growth;
mod harness;
pub mod nodes;
mod processing;
mod reports;
mod resolve_path;
mod round_trip;
mod routing;
mod rpc;
mod schema_doc;
mod snapshot;
mod surfaces;
mod to_json;
mod validation_schema;

pub use actions::{bind_test_functions, test_catalog};

use crate::case::Case;

/// Runs one case; `Err` carries the failure message.
pub type Handler = fn(&Case) -> Result<(), String>;

/// The runner for `action`, or `None` when no task has implemented it yet.
pub fn handler(action: &str) -> Option<Handler> {
    match action {
        "data_model" => Some(data_model::run),
        "resolve_path" => Some(resolve_path::run),
        "parse_expression_template" => Some(expression::run),
        "validate_common_type" => Some(common_type::run),
        "common_types_schema" => Some(schema_doc::run_common_types),
        "agent_to_renderer_schema" => Some(schema_doc::run_agent_to_renderer),
        "round_trip" => Some(round_trip::run),
        "from_json" => Some(from_json::run),
        "to_json" => Some(to_json::run),
        "derive" => Some(derive::run),
        "validation_schema" => Some(validation_schema::run),
        "process_messages" => Some(processing::run),
        "validate" => Some(processing::validate),
        "get_renderer_capabilities" => Some(reports::capabilities),
        "get_renderer_data_model" => Some(reports::data_model),
        "evaluate_function" => Some(functions::run),
        "select_catalog" => Some(functions::select),
        "dispatch_action" => Some(actions::run),
        "handle_rpc" => Some(rpc::run),
        "route_agent_function" => Some(routing::run),
        "measure_growth" => Some(growth::run),
        "resolve_nodes" => Some(nodes::run),
        _ => None,
    }
}
