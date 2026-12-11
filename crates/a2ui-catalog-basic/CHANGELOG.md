# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.0](https://github.com/oku-theory/a2ui-rs/compare/a2ui-catalog-basic-v0.4.0...a2ui-catalog-basic-v0.5.0) - 2026-12-11

### Added

- *(runtime,catalog-basic)* accessibility, invoke_with and fresh_catalog, with the Plan 6 design (t-2027) ([#31](https://github.com/oku-theory/a2ui-rs/pull/31))
- *(runtime,conformance)* node resolution, templates and change sets (Plan 5, t-1689) ([#30](https://github.com/oku-theory/a2ui-rs/pull/30))
- *(runtime,conformance)* actions, RPC and agent routing (Plan 4b, t-1710) ([#26](https://github.com/oku-theory/a2ui-rs/pull/26))

### Fixed

- *(conformance)* strict Resolved snapshots, and validator failure shapes pinned to upstream (t-2093) (t-2094) ([#33](https://github.com/oku-theory/a2ui-rs/pull/33))

## [0.4.0](https://github.com/oku-theory/a2ui-rs/compare/a2ui-catalog-basic-v0.3.0...a2ui-catalog-basic-v0.4.0) - 2026-12-05

### Added

- *(runtime)* evaluation, function registry and basic functions (t-1709) ([#20](https://github.com/oku-theory/a2ui-rs/pull/20))

## [0.3.0](https://github.com/oku-theory/a2ui-rs/compare/a2ui-catalog-basic-v0.2.0...a2ui-catalog-basic-v0.3.0) - 2026-11-15

### Added

- *(catalog-basic)* [**breaking**] load the basic catalog once and share it (t-1572)

## [0.2.0](https://github.com/oku-theory/a2ui-rs/compare/a2ui-catalog-basic-v0.1.0...a2ui-catalog-basic-v0.2.0) - 2026-11-14

### Added

- *(runtime)* build Catalog::validation_schema in upstream's flattened shape (t-1577)
- *(catalog-basic)* embed the v1.0 basic catalog and run the from_json cases (t-1559)

### Other

- build the packaged crates and publish what was built (t-1629)
