//! Harness running the upstream A2UI conformance suites against `a2ui-runtime`.
//!
//! [`Case`] is one YAML test case, [`Skips`] the skip list, [`handlers::handler`]
//! maps an action to its runner, and [`Manifest`] writes upstream's executed-case records.

mod case;
mod compare;
pub mod handlers;
mod keys;
mod manifest;
mod outbound;
mod paths;
mod skips;
mod upgrades;

pub use case::{Case, UPSTREAM_DEFAULT_VERSION, VersionError, load_suite, parse_suite};
pub use compare::{expect_error, json_eq, schema_eq};
pub use keys::{assert_case_keys, assert_known_keys};
pub use manifest::{Manifest, Status};
pub use outbound::{check_renderer_error, validate_renderer_message};
pub use paths::{read_json, upstream_root};
pub use skips::Skips;
pub use upgrades::Upgrades;
