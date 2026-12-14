//! The mounted view against its golden server-rendered markup.

use leptos::web_sys::{DomParser, HtmlElement, SupportedType};

use super::a11y::DomSnapshot;
use super::dom_snapshot::snapshot;
use super::golden::without_index;

/// The attributes only an effect writes, so only a mounted view has: a Slider's
/// `aria-valuetext` is the value the browser clamped and snapped, which no server can know.
const EFFECT_ONLY: &[&str] = &["aria-valuetext"];

/// Where the view mounted in `parent` and the golden markup `golden` disagree.
///
/// The markup is parsed by a `DOMParser`, into a document of its own where no script runs. Ids
/// are compared without their mount index, which differs between two renders by design, and the
/// mounted view's [`EFFECT_ONLY`] attributes are left out.
pub fn parity(golden: &str, parent: &HtmlElement, at: &str) -> Vec<String> {
    let Some(mounted) = parent.first_element_child() else {
        return vec![format!("{at}: parity: nothing is mounted")];
    };
    let parsed = DomParser::new()
        .and_then(|parser| parser.parse_from_string(golden, SupportedType::TextHtml));
    let Ok(parsed) = parsed else {
        return vec![format!("{at}: parity: the golden markup does not parse")];
    };
    let Some(rendered) = parsed.body().and_then(|body| body.first_element_child()) else {
        return vec![format!("{at}: parity: the golden markup has no element")];
    };
    let (mounted, rendered) = (
        indexless(snapshot(&mounted)),
        indexless(snapshot(&rendered)),
    );
    if mounted == rendered {
        Vec::new()
    } else {
        vec![format!(
            "{at}: the mounted view differs from the golden server-rendered markup\n  mounted {mounted:?}\n  golden  {rendered:?}"
        )]
    }
}

/// `tree` without its [`EFFECT_ONLY`] attributes, its generated ids without their mount index.
fn indexless(mut tree: DomSnapshot) -> DomSnapshot {
    tree.attributes
        .retain(|name, _| !EFFECT_ONLY.contains(&name.as_str()));
    for value in tree.attributes.values_mut() {
        *value = without_index(value);
    }
    tree.children = tree.children.into_iter().map(indexless).collect();
    tree
}
