//! The frame of one node: its renderer or fallback, and what a renderer reads of the node.
//!
//! A frame reads the node's kind and state once: they never change under one [`NodeId`] (the
//! runtime replaces such a node), so the renderer runs once per node and its element survives
//! every later update. Children are a keyed list over their [`NodeId`]s, so a child keeps its
//! element while its siblings come, go or move.

use std::rc::Weak;

use a2ui_runtime::{Accessibility, NodeId, NodeState, Prop, Severity};
use leptos::prelude::{
    AnyView, ClassAttribute, CollectView, CustomAttribute, ElementChild, For, Get, GetUntracked,
    GlobalAttributes, IntoAny, LocalStorage, Memo, RwSignal, StoredValue, With, WithValue, untrack,
};
use leptos::tachys::html::attribute::custom::custom_attribute;
use leptos::tachys::view::add_attr::AddAnyAttr;
use leptos::view;

use crate::a11y;
use crate::components;
use crate::error::{Error, NoRendererSnafu, UnknownSnafu, UnsupportedStateSnafu};
use crate::fallback;
use crate::host::Inner;
use crate::url_policy::Source;
use crate::view::NodeView;

/// What every frame of one mounted surface shares.
pub(crate) struct FrameData {
    /// The host; a frame outliving it renders nothing.
    pub(crate) inner: Weak<Inner>,
    /// The surface's mount index on the page, in the ids it generates.
    pub(crate) index: u32,
    /// The surface's id, which a write names.
    pub(crate) surface: String,
}

/// The frames' shared data, owned by the surface's mount.
pub(crate) type Frame = StoredValue<FrameData, LocalStorage>;

/// What a renderer reads of its node: its props, its children's frames and its element ids.
///
/// Reads are tracked: called inside a reactive closure of the view, they update the DOM when
/// the node changes. A node destroyed meanwhile reads as having nothing.
#[derive(Clone, Copy)]
pub struct NodeCtx {
    frame: Frame,
    /// The surface's mount index, read once so an id never depends on the frame's lifetime.
    index: u32,
    node: NodeId,
    signal: RwSignal<NodeView>,
}

impl std::fmt::Debug for NodeCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeCtx")
            .field("node", &self.node)
            .finish_non_exhaustive()
    }
}

impl NodeCtx {
    /// The node this context reads.
    pub fn node(&self) -> NodeId {
        self.node
    }

    /// The property called `name`, tracked.
    pub fn prop(&self, name: &str) -> Option<Prop> {
        self.signal
            .try_with(|view| view.prop(name).cloned())
            .flatten()
    }

    /// Whether the node has an `accessibility.label`.
    ///
    /// A `div` is generic and ARIA ignores a name on it: a labelled one needs a role.
    pub(crate) fn labelled(&self) -> bool {
        self.signal
            .try_with(|view| a11y::label(view.accessibility.as_ref()).is_some())
            .unwrap_or(false)
    }

    /// The node's `accessibility.label`, tracked.
    pub(crate) fn label(&self) -> Option<String> {
        self.signal
            .try_with(|view| a11y::label(view.accessibility.as_ref()))
            .flatten()
    }

    /// The media URL property `name` holds, as the host's URL policy judges it, tracked.
    ///
    /// A frame outliving its host has no policy to ask: its URL is blocked.
    pub(crate) fn source(&self, name: &str) -> Source {
        let url = components::string(self.prop(name));
        self.frame
            .try_with_value(|data| {
                let inner = data.inner.upgrade()?;
                Some(Source::of(url, inner.url_policy()))
            })
            .flatten()
            .unwrap_or(Source::Blocked)
    }

    /// The ids of the node's description and check messages, while it has them, tracked.
    ///
    /// The frame renders both elements; a control names them in its own `aria-describedby`.
    pub(crate) fn described_by(&self) -> Option<String> {
        let (described, failed) = self
            .signal
            .try_with(|view| {
                (
                    a11y::description(view.accessibility.as_ref()).is_some(),
                    checks_shown(view)
                        && view
                            .validation
                            .as_ref()
                            .is_some_and(|validation| !validation.results.is_empty()),
                )
            })
            .unwrap_or_default();
        let ids: Vec<String> = [
            described.then(|| self.dom_id("description")),
            failed.then(|| self.dom_id("checks")),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!ids.is_empty()).then(|| ids.join(" "))
    }

    /// Whether a check of severity error failed, tracked: the node is invalid.
    pub(crate) fn invalid(&self) -> bool {
        self.signal
            .try_with(|view| {
                view.validation
                    .as_ref()
                    .is_some_and(|validation| !validation.is_valid)
            })
            .unwrap_or(false)
    }

    /// `aria-invalid`'s value: `"true"` while the node is invalid, else none, tracked.
    pub(crate) fn aria_invalid(&self) -> Option<&'static str> {
        self.invalid().then_some("true")
    }

    /// `aria-errormessage`'s value: the check messages' id while the node is invalid, tracked.
    ///
    /// A hidden node has no messages region, so it names none.
    pub(crate) fn error_message(&self) -> Option<String> {
        let shown = self.signal.try_with(checks_shown).unwrap_or(false);
        (shown && self.invalid()).then(|| self.dom_id("checks"))
    }

    /// The frame of node `node`: its renderer's view, or its fallback.
    pub fn child(&self, node: NodeId) -> AnyView {
        node_frame(self.frame, node)
    }

    /// The frames of the nodes property `name` lists, keyed by [`NodeId`], in declared order.
    ///
    /// A `Node` property is a list of one; any other property, or none, renders nothing. A component
    /// listed twice is two nodes, each with its own key, as the runtime makes them.
    pub fn children(&self, name: &str) -> AnyView {
        let ctx = *self;
        let name = name.to_owned();
        let frame = self.frame;
        view! {
            <For
                each=move || ctx.child_ids(&name)
                key=|node: &NodeId| *node
                children=move |node| node_frame(frame, node)
            />
        }
        .into_any()
    }

    /// An element id for the node's part `part`: `a2ui-<mount>-<node>-<part>`.
    ///
    /// `<mount>` is the surface's mount index, unique on the page across hosts, and `<node>` the
    /// numeric node id: never an agent's component id, so no agent can make two elements share it.
    pub fn dom_id(&self, part: &str) -> String {
        format!("a2ui-{}-{}-{part}", self.index, self.node.get())
    }

    /// Writes `value` through the node's bound property `property`, as the user's input.
    ///
    /// An error goes to the host's error callback. A frame outliving its host, or disposed with
    /// its mount, writes nothing.
    pub fn write(&self, property: &str, value: serde_json::Value) {
        let node = self.node;
        let host = self
            .frame
            .try_with_value(|data| Some((data.inner.upgrade()?, data.surface.clone())))
            .flatten();
        if let Some((inner, surface)) = host {
            inner.write(&surface, node, property, value);
        }
    }

    /// Fires the node's action property `property`; `user_activation` is `true` for a gesture.
    ///
    /// An error goes to the host's error callback. A frame outliving its host, or disposed with
    /// its mount, fires nothing.
    pub fn invoke(&self, property: &str, user_activation: bool) {
        let node = self.node;
        let host = self
            .frame
            .try_with_value(|data| Some((data.inner.upgrade()?, data.surface.clone())))
            .flatten();
        if let Some((inner, surface)) = host {
            inner.invoke(&surface, node, property, user_activation);
        }
    }

    /// The ids property `name` lists, tracked.
    pub(crate) fn child_ids(&self, name: &str) -> Vec<NodeId> {
        match self.prop(name) {
            Some(Prop::Nodes(nodes)) => nodes,
            Some(Prop::Node(node)) => vec![node],
            _ => Vec::new(),
        }
    }
}

/// The view of node `node`: its renderer's, with its data attributes, or its fallback.
///
/// The renderer runs untracked, so the view around the frame never re-runs it.
pub(crate) fn node_frame(frame: Frame, node: NodeId) -> AnyView {
    let Some((inner, index)) = frame
        .try_with_value(|data| Some((data.inner.upgrade()?, data.index)))
        .flatten()
    else {
        return ().into_any();
    };
    let held = inner
        .signal(node)
        .and_then(|signal| Some((signal, signal.try_get_untracked()?)));
    let Some((signal, view)) = held else {
        inner.report_host(UnknownSnafu { node: node.get() }.build().into());
        return fallback::render_error(None);
    };
    match view.state {
        NodeState::Pending => fallback::pending(&view),
        NodeState::UnknownType => fallback::unknown_type(&view),
        NodeState::Resolved => {
            let ctx = NodeCtx {
                frame,
                index,
                node,
                signal,
            };
            let renderer = view.kind.as_deref().and_then(|kind| inner.renderer(kind));
            let rendered = match renderer {
                Some(render) => untrack(|| render(&ctx)),
                None => Err(NoRendererSnafu { node: node.get() }.build().into()),
            };
            match rendered {
                Ok(rendered) => framed(rendered, &view, ctx),
                Err(error) => {
                    inner.report_host(error);
                    fallback::render_error(Some(&view))
                }
            }
        }
        _ => {
            inner.report_host(Error::from(
                UnsupportedStateSnafu { node: node.get() }.build(),
            ));
            fallback::render_error(Some(&view))
        }
    }
}

/// `rendered` with the node's data, accessibility and weight attributes, and its description.
///
/// The data attributes are fixed; the others follow the node. The description is a visually
/// hidden sibling the element's `aria-describedby` names, present while the node has one.
fn framed(rendered: AnyView, view: &NodeView, ctx: NodeCtx) -> AnyView {
    let signal = ctx.signal;
    let read = move |map: fn(Option<&Accessibility>) -> Option<String>| {
        move || {
            signal
                .try_with(|view| map(view.accessibility.as_ref()))
                .flatten()
        }
    };
    let description = read(a11y::description);
    let describedby = ctx.dom_id("description");
    let hidden = move || {
        signal
            .try_with(|view| a11y::hidden(view.accessibility.as_ref()))
            .unwrap_or(false)
            .then_some("")
    };
    let element = rendered.add_any_attr((
        custom_attribute("data-node", view.component_id.clone()),
        custom_attribute("data-component", view.kind.clone()),
        custom_attribute("data-state", "resolved"),
        custom_attribute("aria-label", read(a11y::label)),
        custom_attribute("aria-describedby", move || ctx.described_by()),
        custom_attribute("aria-live", move || {
            signal
                .try_with(|view| a11y::live(view.accessibility.as_ref()))
                .flatten()
        }),
        custom_attribute("hidden", hidden),
        custom_attribute("aria-hidden", move || hidden().map(|_| "true")),
        custom_attribute("inert", hidden),
    ));
    // Set through the CSSOM, which a strict `style-src-attr` allows, never as a `style` attribute.
    let element = element.add_any_attr(leptos::tachys::html::style::style((
        "flex-grow",
        move || weight(ctx.prop("weight")),
    )));
    let sibling = move || {
        description().map(|text| {
            leptos::html::span()
                .class("a2ui-visually-hidden")
                .id(describedby.clone())
                .child(text)
        })
    };
    (element, sibling, checks(ctx)).into_any()
}

/// The polite live region of a node with checks: one `.a2ui-check` per failed check, in order.
///
/// It is rendered while the node has checks, passing or not, and is not hidden, so it is in the DOM before a
/// message is: a screen reader announces a message that appears in it. Each message carries its
/// severity and code; `data-empty` marks the region with none, which the structural CSS takes out
/// of the flow.
fn checks(ctx: NodeCtx) -> impl Fn() -> Option<AnyView> + 'static {
    let signal = ctx.signal;
    let held = Memo::new(move |_| signal.try_with(checks_shown).unwrap_or(false));
    let results = Memo::new(move |_| {
        signal
            .try_with(|view| {
                view.validation
                    .as_ref()
                    .map(|validation| validation.results.clone())
            })
            .flatten()
            .unwrap_or_default()
    });
    let id = ctx.dom_id("checks");
    move || {
        held.get().then(|| {
            leptos::html::span()
                .class("a2ui-checks")
                .id(id.clone())
                .attr("aria-live", "polite")
                .attr("data-empty", move || {
                    results.with(Vec::is_empty).then_some("")
                })
                .child(move || {
                    results
                        .get()
                        .into_iter()
                        .map(|result| {
                            leptos::html::span()
                                .class("a2ui-check")
                                .attr("data-severity", severity(result.severity))
                                .attr("data-code", result.code)
                                .child(result.message.unwrap_or_default())
                        })
                        .collect_view()
                })
                .into_any()
        })
    }
}

/// Whether `view` has a check messages region: it has checks and is not hidden.
///
/// A hidden node takes its messages out of the page and the accessibility tree with it, as it
/// does its description: the region is a sibling, so the node's `hidden` would not reach it.
fn checks_shown(view: &NodeView) -> bool {
    view.validation.is_some() && !a11y::hidden(view.accessibility.as_ref())
}

/// The name of `severity`, as the protocol spells it.
///
/// A severity added later reads as `info`: whether a node is valid is the runtime's verdict,
/// never this name's.
fn severity(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        _ => "info",
    }
}

/// The `flex-grow` of a `weight` prop: a finite, non-negative number, else none.
fn weight(prop: Option<Prop>) -> Option<String> {
    let weight = components::value(prop)?.as_f64()?;
    (weight.is_finite() && weight >= 0.0).then(|| weight.to_string())
}

/// The index of the next surface mounted or rendered to HTML, by any host.
#[cfg(any(feature = "ssr", target_arch = "wasm32"))]
pub(crate) fn next_mount_index() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static MOUNTS: AtomicU32 = AtomicU32::new(0);
    MOUNTS.fetch_add(1, Ordering::Relaxed)
}

/// The view of a mounted surface: the frame of its root, whichever node that is.
#[cfg(any(feature = "ssr", target_arch = "wasm32"))]
pub(crate) fn surface_view(data: FrameData, root: RwSignal<Option<NodeId>>) -> AnyView {
    let frame = StoredValue::new_local(data);
    leptos::html::div()
        .class("a2ui-surface")
        .child(move || {
            leptos::prelude::Get::try_get(&root)
                .flatten()
                .map(|node| node_frame(frame, node))
        })
        .into_any()
}

#[cfg(all(test, target_arch = "wasm32"))]
#[path = "frame_browser_tests.rs"]
mod browser_tests;
