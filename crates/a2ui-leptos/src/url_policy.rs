//! The filter every media URL passes before it reaches a `src` or a `poster`.
//!
//! The closed set is `http`, `https` and references with no scheme (path- or scheme-relative);
//! every other scheme, `javascript:` and `data:` among them, is refused. The scheme is read as a
//! browser's URL parser reads it, never as a prefix, and in a browser the page's own parser
//! confirms it. A host may narrow the set; it cannot widen it.

use std::fmt;
use std::rc::Rc;

/// The schemes a media URL may name, compared after lowering ASCII case.
const SCHEMES: [&str; 2] = ["http", "https"];

/// The host's own check of a URL of the closed set.
type Narrow = Rc<dyn Fn(&str) -> bool>;

/// Which media URLs the host lets a surface load.
///
/// [`UrlPolicy::default`] admits the closed set alone; [`UrlPolicy::narrowed`] also asks the
/// host. A refused URL is never requested: a refused media source renders the hidden
/// `span.a2ui-blocked` (`data-state="blocked-url"`) in place of its element, and a refused
/// poster is left out while the video stays.
#[derive(Clone, Default)]
pub struct UrlPolicy {
    narrow: Option<Narrow>,
}

impl fmt::Debug for UrlPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UrlPolicy")
            .field("narrowed", &self.narrow.is_some())
            .finish()
    }
}

impl UrlPolicy {
    /// The policy that admits a URL of the closed set only when `allows` returns `true` for it.
    ///
    /// `allows` sees the URL as the agent sent it, and never one of another scheme: a host may
    /// check its origin against a list, which also keeps tracking pixels out.
    pub fn narrowed(allows: impl Fn(&str) -> bool + 'static) -> Self {
        Self {
            narrow: Some(Rc::new(allows)),
        }
    }

    /// Whether `url` may be a media source: `http`, `https` or relative, and allowed by the host.
    pub fn check(&self, url: &str) -> bool {
        let admitted = match scheme(url) {
            Some(scheme) => SCHEMES.contains(&scheme.as_str()),
            None => true,
        };
        admitted && page_admits(url) && self.narrow.as_ref().is_none_or(|allows| allows(url))
    }
}

/// What a media URL property gives its element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// No URL, or a blank one: the element has no source and is not blocked.
    Empty,
    /// A URL the policy admits, as the agent sent it.
    Allowed(String),
    /// A URL the policy refuses: the element is replaced by the hidden blocked marker.
    Blocked,
}

impl Source {
    /// The source of `url` under `policy`.
    ///
    /// A blank URL is empty, never a source: the page would resolve it to itself.
    pub(crate) fn of(url: String, policy: &UrlPolicy) -> Self {
        if url.trim_matches(|c: char| c <= ' ').is_empty() {
            Self::Empty
        } else if policy.check(&url) {
            Self::Allowed(url)
        } else {
            Self::Blocked
        }
    }

    /// The URL to set, when there is one.
    pub(crate) fn url(self) -> Option<String> {
        match self {
            Self::Allowed(url) => Some(url),
            Self::Empty | Self::Blocked => None,
        }
    }
}

/// The scheme of `url`, lowered, as the URL parser reads it; `None` for a relative reference.
///
/// The parser first drops leading and trailing C0 controls and spaces and every tab and newline;
/// a scheme is then an ASCII letter followed by letters, digits, `+`, `-` and `.`, ended by `:`.
pub(crate) fn scheme(url: &str) -> Option<String> {
    let mut chars = url
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'));
    let first = chars.next().filter(char::is_ascii_alphabetic)?;
    let mut scheme = String::from(first.to_ascii_lowercase());
    for c in chars {
        match c {
            ':' => return Some(scheme),
            c if c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.') => {
                scheme.push(c.to_ascii_lowercase());
            }
            _ => return None,
        }
    }
    None
}

/// Whether the page's URL parser resolves `url`, against the document's base, to `http(s)`.
///
/// It is the second authority: a relative reference on a page served from another scheme, or a
/// URL the parser reads otherwise, is refused here.
#[cfg(target_arch = "wasm32")]
fn page_admits(url: &str) -> bool {
    let base = leptos::prelude::document().base_uri().ok().flatten();
    let parsed = match base {
        Some(base) => web_sys::Url::new_with_base(url, &base),
        None => web_sys::Url::new(url),
    };
    parsed.is_ok_and(|parsed| matches!(parsed.protocol().as_str(), "http:" | "https:"))
}

/// Natively there is no page: the scheme read above is the only authority.
#[cfg(not(target_arch = "wasm32"))]
fn page_admits(_url: &str) -> bool {
    true
}

#[cfg(test)]
#[path = "url_policy_tests.rs"]
mod tests;
