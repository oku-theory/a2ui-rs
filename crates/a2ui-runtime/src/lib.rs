//! Renderer-side runtime for the A2UI v1.0 protocol.
//!
//! The crate holds surface state and evaluates bindings without rendering,
//! async runtime or I/O, so any UI framework (and the browser) can embed it.
//!
//! Key items: [`Pointer`] (normalized RFC 6901 pointers), [`DataModel`] (pointer-addressed JSON),
//! [`Write`] (one committed change), [`Error`] (classified by [`Category`] and [`ErrorCode`]),
//! [`Watchers`] (observers a write notifies), [`resolve_path`] (scoped relative paths) and
//! [`parse_template`] (`${...}` expression templates), [`common_types_schema`] and
//! [`agent_to_renderer_schema`] (the embedded v1.0 schemas), [`validate_common_type`] (a value
//! against one common type) and [`Catalog`] (a loaded v1.0 catalog, with [`ComponentDef`],
//! [`FunctionDef`] and [`AllowedCallers`] and [`ComponentShape`]) and [`CatalogLookup`] (finds the
//! catalogs nested calls run in), derived with [`Catalog::derive`] from [`DeriveEntry`] values into
//! a [`Derivation`], and [`AgentMessage`] (one message read from JSON, with its six bodies, whose
//! faults carry a [`Detail`]), [`FunctionRegistry`] (binds implementations to catalog functions,
//! with [`CallContext`] and the [`coerce`] conversions), [`Evaluator`] (evaluates bindings and
//! calls in a [`Scope`] into an [`Evaluation`], at most [`MAX_EVALUATION_DEPTH`] deep and
//! [`MAX_EVALUATION_STEPS`] steps, its text within [`MAX_INTERPOLATED_BYTES`], with
//! [`select_catalog`] and [`select_supported`]), [`DialectRegex`] (the A2UI regex dialect, within
//! [`MAX_PATTERN_CHARS`], [`MAX_PROGRAM`] and [`MAX_VALUE_CHARS`]), and
//! [`Clock`] (the time a processor reads, with [`FixedClock`] for tests), and
//! [`MessageProcessor`] (applies messages to each [`Surface`], checked against a [`CatalogSet`]
//! under [`ValidationRules`] within [`StateLimits`], returning an [`Outcome`] and reporting the
//! renderer's capabilities and data models), and, when built with nodes, the tree of [`Node`]s
//! each surface resolves to: a [`NodeId`], a [`NodeState`] and one [`Prop`] per property, with
//! [`Validation`] (its [`CheckResult`]s and their [`Severity`]); a [`ChangeSet`] lists the
//! [`NodeChange`]s, data paths and surfaces a processor changed.

mod action;
mod bundle;
mod catalog;
mod clock;
pub mod coerce;
mod context;
mod data;
mod detail;
mod error;
mod evaluate;
mod expression;
mod function;
mod ident;
mod keys;
mod limits;
mod message;
mod node;
mod pointer;
mod processor;
mod quoted;
mod regex;
mod rpc;
mod schema;
mod subscribe;
mod surface;
mod validator;
pub use subscribe::Watchers;

pub use action::{Action, ActionScope, Gesture};
pub use catalog::{
    AllowedCallers, Catalog, CatalogLookup, CatalogSet, ComponentDef, ComponentShape, Derivation,
    DeriveEntry, FunctionDef,
};
pub use clock::{Clock, FixedClock};
pub use context::resolve_path;
pub use data::{DataModel, Write};
pub use detail::{Detail, DetailCode};
pub use error::{Category, Error, ErrorCode};
pub use evaluate::{
    AgentRequest, Evaluation, Evaluator, MAX_EVALUATION_DEPTH, MAX_EVALUATION_STEPS,
    MAX_INTERPOLATED_BYTES, Mode, Routed, Router, Scope, select_catalog, select_supported,
};
pub use expression::{Expr, MAX_DEPTH, MAX_TEMPLATE_CHARS, MAX_TEMPLATE_PARTS, parse_template};
pub use function::{Args, CallContext, FunctionRegistry, Implementation};
pub use message::{
    ActionMessage, AgentFunctionResponse, AgentMessage, Batch, CallRendererFunction, CreateSurface,
    DeleteSurface, MessageLimits, RendererMessage, UpdateComponents, UpdateDataModel,
};
pub use node::{
    Accessibility, CheckResult, Live, Node, NodeId, NodeState, Prop, Severity, Validation,
};
pub use pointer::{MAX_LIST_INDEX, Pointer};
pub use processor::{
    ChangeSet, MessageProcessor, NodeChange, Outcome, Pass, Resolved, Settled, StateLimits,
    ValidationRules,
};
pub use regex::{DialectRegex, MAX_PATTERN_CHARS, MAX_PROGRAM, MAX_VALUE_CHARS};
pub use rpc::CallFailure;
pub use schema::{agent_to_renderer_schema, common_types_schema, validate_common_type};
pub use surface::Surface;
