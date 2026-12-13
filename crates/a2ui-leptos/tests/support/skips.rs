//! The leptos suites' skip list, `skips.toml`: a case named there is not run, for its reason.

use a2ui_conformance::Skips;

const TEXT: &str = include_str!("skips.toml");

/// The parsed skip list.
pub fn skips() -> Result<Skips, String> {
    Skips::parse(TEXT)
}
