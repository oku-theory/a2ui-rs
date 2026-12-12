//! The WAI-ARIA 1.2 facts the accessibility checker needs: each `aria-*` attribute's value type,
//! the roles that may carry it, and an element's implicit role.

use std::collections::{BTreeMap, BTreeSet};

/// What values an `aria-*` attribute takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    /// `true` or `false`.
    Boolean,
    /// `true`, `false` or `undefined`.
    OptionalBoolean,
    /// `true`, `false`, `mixed` or `undefined`.
    Tristate,
    /// One of the listed tokens.
    Token(&'static [&'static str]),
    /// One element id present in the page.
    IdRef,
    /// Space-separated element ids, each present in the page.
    IdRefs,
    /// A whole number.
    Integer,
    /// A decimal number.
    Number,
    /// Any text.
    String,
}

/// An `aria-*` attribute: its value type and the roles allowed it (`None`: every role).
#[derive(Debug, Clone, Copy)]
pub struct Attribute {
    /// The values it takes.
    pub value: ValueType,
    /// The roles that may carry it, subclass roles included; `None` for a global attribute.
    pub roles: Option<&'static [&'static str]>,
}

/// The WAI-ARIA 1.2 roles, abstract roles excluded.
const ROLES: &[&str] = &[
    "alert",
    "alertdialog",
    "application",
    "article",
    "banner",
    "blockquote",
    "button",
    "caption",
    "cell",
    "checkbox",
    "code",
    "columnheader",
    "combobox",
    "complementary",
    "contentinfo",
    "definition",
    "deletion",
    "dialog",
    "directory",
    "document",
    "emphasis",
    "feed",
    "figure",
    "form",
    "generic",
    "grid",
    "gridcell",
    "group",
    "heading",
    "img",
    "insertion",
    "link",
    "list",
    "listbox",
    "listitem",
    "log",
    "main",
    "marquee",
    "math",
    "menu",
    "menubar",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "meter",
    "navigation",
    "none",
    "note",
    "option",
    "paragraph",
    "presentation",
    "progressbar",
    "radio",
    "radiogroup",
    "region",
    "row",
    "rowgroup",
    "rowheader",
    "scrollbar",
    "search",
    "searchbox",
    "separator",
    "slider",
    "spinbutton",
    "status",
    "strong",
    "subscript",
    "superscript",
    "switch",
    "tab",
    "table",
    "tablist",
    "tabpanel",
    "term",
    "textbox",
    "time",
    "timer",
    "toolbar",
    "tooltip",
    "tree",
    "treegrid",
    "treeitem",
];

const RANGE: &[&str] = &[
    "meter",
    "progressbar",
    "scrollbar",
    "separator",
    "slider",
    "spinbutton",
];
const TABLE: &[&str] = &["grid", "table", "treegrid"];
const CELL: &[&str] = &["cell", "columnheader", "gridcell", "rowheader"];
const CELL_OR_ROW: &[&str] = &["cell", "columnheader", "gridcell", "row", "rowheader"];
const SET_ITEM: &[&str] = &[
    "article",
    "listitem",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "option",
    "radio",
    "row",
    "tab",
    "treeitem",
];

/// The attribute `name` (with its `aria-` prefix), or `None` when ARIA 1.2 has no such attribute.
#[expect(
    clippy::too_many_lines,
    reason = "one table of the ARIA 1.2 attributes, read better whole"
)]
pub fn attribute(name: &str) -> Option<Attribute> {
    use ValueType::{
        Boolean, IdRef, IdRefs, Integer, Number, OptionalBoolean, String, Token, Tristate,
    };
    let global = |value| Attribute { value, roles: None };
    let only = |value, roles| Attribute {
        value,
        roles: Some(roles),
    };
    Some(match name {
        "aria-atomic" | "aria-busy" | "aria-disabled" => global(Boolean),
        "aria-hidden" => global(OptionalBoolean),
        "aria-controls" | "aria-describedby" | "aria-flowto" | "aria-labelledby" | "aria-owns" => {
            global(IdRefs)
        }
        "aria-details" | "aria-errormessage" => global(IdRef),
        "aria-label" | "aria-description" | "aria-keyshortcuts" | "aria-roledescription" => {
            global(String)
        }
        "aria-current" => global(Token(&[
            "page", "step", "location", "date", "time", "true", "false",
        ])),
        "aria-haspopup" => global(Token(&[
            "false", "true", "menu", "listbox", "tree", "grid", "dialog",
        ])),
        "aria-invalid" => global(Token(&["grammar", "false", "spelling", "true"])),
        "aria-live" => global(Token(&["assertive", "off", "polite"])),
        "aria-relevant" | "aria-braillelabel" | "aria-brailleroledescription" => global(String),
        "aria-dropeffect" => global(String),
        "aria-grabbed" => global(OptionalBoolean),
        "aria-colcount" | "aria-rowcount" => only(Integer, TABLE),
        "aria-colindex" | "aria-rowindex" => only(Integer, CELL_OR_ROW),
        "aria-colspan" | "aria-rowspan" => only(Integer, CELL),
        "aria-checked" => only(
            Tristate,
            &[
                "checkbox",
                "menuitemcheckbox",
                "menuitemradio",
                "option",
                "radio",
                "switch",
                "treeitem",
            ],
        ),
        "aria-pressed" => only(Tristate, &["button"]),
        "aria-expanded" => only(
            OptionalBoolean,
            &[
                "application",
                "button",
                "checkbox",
                "columnheader",
                "combobox",
                "gridcell",
                "link",
                "listbox",
                "menuitem",
                "menuitemcheckbox",
                "menuitemradio",
                "row",
                "rowheader",
                "switch",
                "tab",
                "treeitem",
            ],
        ),
        "aria-selected" => only(
            OptionalBoolean,
            &[
                "columnheader",
                "gridcell",
                "option",
                "row",
                "rowheader",
                "tab",
                "treeitem",
            ],
        ),
        "aria-modal" => only(Boolean, &["alertdialog", "dialog"]),
        "aria-multiline" => only(Boolean, &["searchbox", "textbox"]),
        "aria-multiselectable" => {
            only(Boolean, &["grid", "listbox", "tablist", "tree", "treegrid"])
        }
        "aria-readonly" => only(
            Boolean,
            &[
                "checkbox",
                "columnheader",
                "combobox",
                "grid",
                "gridcell",
                "listbox",
                "menuitemcheckbox",
                "menuitemradio",
                "radiogroup",
                "rowheader",
                "searchbox",
                "slider",
                "spinbutton",
                "switch",
                "textbox",
                "treegrid",
            ],
        ),
        "aria-required" => only(
            Boolean,
            &[
                "checkbox",
                "columnheader",
                "combobox",
                "gridcell",
                "listbox",
                "radiogroup",
                "rowheader",
                "searchbox",
                "spinbutton",
                "switch",
                "textbox",
                "tree",
                "treegrid",
            ],
        ),
        "aria-orientation" => only(
            Token(&["horizontal", "undefined", "vertical"]),
            &[
                "listbox",
                "menu",
                "menubar",
                "radiogroup",
                "scrollbar",
                "separator",
                "slider",
                "tablist",
                "toolbar",
                "tree",
                "treegrid",
            ],
        ),
        "aria-autocomplete" => only(
            Token(&["both", "inline", "list", "none"]),
            &["combobox", "searchbox", "textbox"],
        ),
        "aria-placeholder" => only(String, &["searchbox", "textbox"]),
        "aria-activedescendant" => only(
            IdRef,
            &[
                "application",
                "combobox",
                "grid",
                "group",
                "listbox",
                "menu",
                "menubar",
                "radiogroup",
                "row",
                "searchbox",
                "spinbutton",
                "tablist",
                "textbox",
                "toolbar",
                "tree",
                "treegrid",
            ],
        ),
        "aria-valuenow" | "aria-valuemin" | "aria-valuemax" => only(Number, RANGE),
        "aria-valuetext" => only(String, RANGE),
        "aria-level" => only(Integer, &["heading", "listitem", "row", "treeitem"]),
        "aria-posinset" | "aria-setsize" => only(Integer, SET_ITEM),
        "aria-sort" => only(
            Token(&["ascending", "descending", "none", "other"]),
            &["columnheader", "rowheader"],
        ),
        _ => return None,
    })
}

/// Whether `value` is a valid value of type `kind`; `ids` are the element ids in the page.
pub fn valid_value(kind: ValueType, value: &str, ids: &BTreeSet<String>) -> bool {
    let value = value.trim();
    match kind {
        ValueType::Boolean => matches!(value, "true" | "false"),
        ValueType::OptionalBoolean => matches!(value, "true" | "false" | "undefined"),
        ValueType::Tristate => matches!(value, "true" | "false" | "mixed" | "undefined"),
        ValueType::Token(tokens) => tokens.contains(&value),
        ValueType::IdRef => ids.contains(value),
        ValueType::IdRefs => {
            let mut refs = value.split_ascii_whitespace().peekable();
            refs.peek().is_some() && refs.all(|id| ids.contains(id))
        }
        ValueType::Integer => value.parse::<i64>().is_ok(),
        ValueType::Number => value.parse::<f64>().is_ok_and(f64::is_finite),
        ValueType::String => true,
    }
}

/// The role of an element: the first ARIA role among its `role` tokens, else the one HTML gives
/// `tag` with `attributes`.
pub fn role(tag: &str, attributes: &BTreeMap<String, String>) -> Option<String> {
    if let Some(explicit) = attributes.get("role").and_then(|role| {
        role.split_ascii_whitespace()
            .map(str::to_ascii_lowercase)
            .find(|token| ROLES.contains(&token.as_str()))
    }) {
        return Some(explicit);
    }
    let has = |name: &str| attributes.contains_key(name);
    let implicit = match tag {
        "button" => "button",
        "a" | "area" if has("href") => "link",
        "dialog" => "dialog",
        "fieldset" => "group",
        "table" => "table",
        "tr" => "row",
        "td" => "cell",
        "th" => "columnheader",
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
        "hr" => "separator",
        "img" if attributes.get("alt").is_some_and(String::is_empty) => "presentation",
        "img" => "img",
        "li" => "listitem",
        "meter" => "meter",
        "ol" | "ul" => "list",
        "option" => "option",
        "progress" => "progressbar",
        "select" if has("multiple") || select_size(attributes) > 1 => "listbox",
        "select" => "combobox",
        "textarea" => "textbox",
        "input" => input_role(
            attributes.get("type").map_or("text", String::as_str),
            has("list"),
        )?,
        _ => return None,
    };
    Some(implicit.to_owned())
}

/// The `size` of a `<select>`, 0 when absent or not a number.
fn select_size(attributes: &BTreeMap<String, String>) -> u32 {
    attributes
        .get("size")
        .and_then(|size| size.trim().parse().ok())
        .unwrap_or(0)
}

/// The implicit role of an `<input type="kind">`, `list` when it names a datalist; `None` for a
/// type with no role (`date`, `time`, `password`, `file`, `color` and the like).
fn input_role(kind: &str, list: bool) -> Option<&'static str> {
    let kind = kind.to_ascii_lowercase();
    let texty = matches!(kind.as_str(), "email" | "search" | "tel" | "text" | "url");
    if list && texty {
        return Some("combobox");
    }
    Some(match kind.as_str() {
        "button" | "image" | "reset" | "submit" => "button",
        "checkbox" => "checkbox",
        "radio" => "radio",
        "range" => "slider",
        "number" => "spinbutton",
        "search" => "searchbox",
        "email" | "tel" | "text" | "url" => "textbox",
        _ => return None,
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "aria_tests.rs"]
mod aria_tests;
