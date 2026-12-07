//! The schema walker slots and props share (Decisions 70 and 121).
//!
//! A [`Visitor`] names the common types a position can hold. The walk follows `properties`,
//! `items`, `prefixItems`, `allOf`, `anyOf`, `oneOf` and `$ref`s, iteratively and within
//! `MAX_ENTRY_EXPANSION` and `MAX_SCHEMA_DEPTH` `$ref` hops, and reports each position as a
//! path of [`SlotStep`]s from the component object.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::Hash;
use std::marker::PhantomData;

use serde_json::{Map, Value};

use super::compile::{Bundle, catalog_too_large, entry_too_deep, entry_too_large};
use super::entries::ComponentAttrs;
use crate::bundle::{REF_KEY, RefPointer};
use crate::error::{Error, MalformedCatalogSnafu};
use crate::limits::{MAX_CATALOG_EXPANSION, MAX_ENTRY_EXPANSION, MAX_SCHEMA_DEPTH};
use crate::quoted::{Quoted, reason};
use crate::schema::common_type_defs;

/// One step of a position's path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SlotStep {
    /// The object property of this name.
    Key(String),
    /// Every item of an array.
    Items,
    /// The array item at this index (`prefixItems`).
    Index(usize),
}

/// A position holding a visitor's leaf, as a path from the component object.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Placed<L> {
    /// The way from the component object to the position's value.
    pub(super) steps: Vec<SlotStep>,
    /// What the position holds.
    pub(super) leaf: L,
}

/// What a walk looks for.
pub(super) trait Visitor {
    /// What a position of interest holds.
    type Leaf: Clone + Eq + Hash;

    /// What the walk calls a position in its errors, when a position under a keyword it cannot
    /// follow, or inside a recursive definition, is refused; `None` drops such positions.
    const REFUSES: Option<&'static str>;

    /// The leaf held by a `$ref` to the common type `name`, if it holds one.
    fn leaf(name: &str) -> Option<Self::Leaf>;

    /// The position of `leaf` found at `steps`, where the visitor may re-root it.
    fn place(steps: Vec<SlotStep>, leaf: Self::Leaf) -> Placed<Self::Leaf>;
}

/// Keywords whose schemas a position may sit under, one schema each.
const SCHEMA_LISTS: [&str; 3] = ["allOf", "anyOf", "oneOf"];

/// Keywords holding one schema the walk cannot follow.
const UNSUPPORTED_ONE: [&str; 9] = [
    "not",
    "if",
    "then",
    "else",
    "additionalProperties",
    "unevaluatedProperties",
    "unevaluatedItems",
    "contains",
    "propertyNames",
];

/// Keywords holding a map of schemas the walk cannot follow.
const UNSUPPORTED_MAPS: [&str; 2] = ["patternProperties", "dependentSchemas"];

/// The positions `V` finds in each kept component, by component name.
pub(super) type PlacedByComponent<V> = BTreeMap<String, Vec<Placed<<V as Visitor>::Leaf>>>;

/// The positions `V` finds in every kept component.
///
/// # Errors
///
/// A `CatalogError` for a position under an unsupported keyword or inside a recursive
/// definition when `V` refuses those, a chain of more than `MAX_SCHEMA_DEPTH` `$ref`s (load
/// rule 11's error), and a walk past `MAX_ENTRY_EXPANSION` (one entry) or
/// `MAX_CATALOG_EXPANSION` (all entries) steps.
pub(super) fn walk_all<V: Visitor>(
    bundle: &Bundle,
    components: &BTreeMap<String, ComponentAttrs>,
) -> Result<PlacedByComponent<V>, Error> {
    let root = bundle.document();
    let mut walk = Walk::<V> {
        root: &root,
        common: common_type_defs()?,
        memo: HashMap::new(),
        total: 0,
        visitor: PhantomData,
    };
    components
        .values()
        .map(|attrs| {
            let found = walk.component(attrs.name(), attrs.schema())?;
            Ok((attrs.name().to_owned(), found))
        })
        .collect()
}

/// The state shared by the walks of one catalog's components.
struct Walk<'r, V: Visitor> {
    /// The bundled document local `$ref`s resolve in.
    root: &'r Value,
    common: &'static Map<String, Value>,
    /// The positions found under each `$ref` target walked so far, by address.
    memo: HashMap<*const Value, Vec<Placed<V::Leaf>>>,
    /// The steps spent on all components so far.
    total: usize,
    visitor: PhantomData<V>,
}

/// A leaf found while scanning one schema, before its `$ref` site is known.
struct Found<L> {
    placed: Placed<L>,
    /// The first unsupported keyword above it, if any.
    under: Option<&'static str>,
}

/// A `$ref` met while scanning one schema, to a schema walked in turn.
struct Site<'r> {
    steps: Vec<SlotStep>,
    under: Option<&'static str>,
    target: &'r Value,
    reference: &'r str,
}

/// One schema being walked: its scan, and the positions of the `$ref`s followed so far.
struct Frame<'r, L> {
    target: &'r Value,
    /// The path from the parent frame's schema to the `$ref` that led here.
    steps: Vec<SlotStep>,
    /// The first unsupported keyword above that `$ref`, if any.
    under: Option<&'static str>,
    sites: std::vec::IntoIter<Site<'r>>,
    found: Vec<Placed<L>>,
    /// The `$ref` closing a cycle through this frame, if any.
    recursive: Option<&'r str>,
}

/// The budget of one component's walk.
struct Budget<'n> {
    name: &'n str,
    spent: usize,
}

impl<'r, V: Visitor> Walk<'r, V> {
    /// The positions of the component `name`, deduplicated, in schema order.
    fn component<'s>(
        &mut self,
        name: &str,
        schema: &'s Value,
    ) -> Result<Vec<Placed<V::Leaf>>, Error>
    where
        'r: 's,
    {
        let mut budget = Budget { name, spent: 0 };
        let mut current = self.frame(schema, Vec::new(), None, &mut budget)?;
        let mut parents: Vec<Frame<'s, V::Leaf>> = Vec::new();
        let mut on_stack = HashMap::from([(address(schema), 0)]);
        loop {
            if let Some(site) = current.sites.next() {
                let key = address(site.target);
                if let Some(found) = self.memo.get(&key) {
                    let placed =
                        compose::<V>(&site.steps, site.under, found, &mut budget, &mut self.total)?;
                    current.found.extend(placed);
                } else if let Some(&at) = on_stack.get(&key) {
                    for frame in parents.iter_mut().skip(at).chain([&mut current]) {
                        frame.recursive.get_or_insert(site.reference);
                    }
                } else {
                    // Each `$ref` hop is a level for load rule 11, so a longer chain breaks it.
                    if parents.len() + 1 > MAX_SCHEMA_DEPTH {
                        return Err(entry_too_deep(name));
                    }
                    on_stack.insert(key, parents.len() + 1);
                    let next = self.frame(site.target, site.steps, site.under, &mut budget)?;
                    parents.push(std::mem::replace(&mut current, next));
                }
                continue;
            }
            on_stack.remove(&address(current.target));
            if let Some(reference) = current.recursive
                && !current.found.is_empty()
            {
                match V::REFUSES {
                    Some(what) => {
                        return Err(malformed(reason![
                            "Component '",
                            Quoted::new(name),
                            "' has a recursive ",
                            what,
                            " through '",
                            Quoted::new(&entry_name(reference)),
                            "'",
                        ]));
                    }
                    None => current.found.clear(),
                }
            }
            let Some(parent) = parents.pop() else {
                return Ok(finish(current.found));
            };
            let done = std::mem::replace(&mut current, parent);
            let placed = compose::<V>(
                &done.steps,
                done.under,
                &done.found,
                &mut budget,
                &mut self.total,
            )?;
            current.found.extend(placed);
            self.memo.insert(address(done.target), done.found);
        }
    }

    /// Scans `target` for direct leaves and the `$ref`s to follow.
    fn frame<'s>(
        &mut self,
        target: &'s Value,
        steps: Vec<SlotStep>,
        under: Option<&'static str>,
        budget: &mut Budget<'_>,
    ) -> Result<Frame<'s, V::Leaf>, Error>
    where
        'r: 's,
    {
        let mut leaves = Vec::new();
        let mut sites = Vec::new();
        let mut pending = vec![(target, Vec::new(), None)];
        while let Some((node, steps, under)) = pending.pop() {
            spend(budget, &mut self.total, 1)?;
            let Value::Object(map) = node else {
                continue;
            };
            if let Some(Value::String(reference)) = map.get(REF_KEY) {
                match self.classify(reference) {
                    Target::Leaf(leaf) => leaves.push(Found {
                        placed: V::place(steps.clone(), leaf),
                        under,
                    }),
                    Target::Schema(target) => sites.push(Site {
                        steps: steps.clone(),
                        under,
                        target,
                        reference,
                    }),
                    Target::None => {}
                }
            }
            let mut children = Vec::new();
            for (key, value) in map {
                subschemas(key, value, &steps, under, &mut children);
            }
            pending.extend(children.into_iter().rev());
        }
        let mut found = Vec::new();
        for leaf in leaves {
            match (leaf.under, V::REFUSES) {
                (None, _) => found.push(leaf.placed),
                (Some(keyword), Some(what)) => {
                    return Err(unsupported(budget.name, what, keyword));
                }
                (Some(_), None) => {}
            }
        }
        Ok(Frame {
            target,
            steps,
            under,
            sites: sites.into_iter(),
            found,
            recursive: None,
        })
    }

    /// What the `$ref` `reference` leads to.
    fn classify(&self, reference: &str) -> Target<'r, V::Leaf> {
        let Some(pointer) = RefPointer::of(reference) else {
            return Target::None;
        };
        // Load refuses own `$defs` shadowing a common type, so the name is the common one.
        if let [section, name] = pointer.tokens()
            && section == "$defs"
            && self.common.contains_key(name.as_ref())
        {
            return V::leaf(name.as_ref()).map_or(Target::None, Target::Leaf);
        }
        // An unresolved `$ref` is load rule 11's to report.
        pointer
            .resolve(self.root)
            .map_or(Target::None, Target::Schema)
    }
}

/// Where a `$ref` leads.
enum Target<'r, L> {
    /// A common type the visitor looks for.
    Leaf(L),
    /// A schema of the catalog, walked in turn.
    Schema(&'r Value),
    /// A common type the visitor ignores, or nothing load rule 11 accepts.
    None,
}

/// Pushes the subschemas of `value`, under the keyword `key`, onto `out`.
fn subschemas<'r>(
    key: &str,
    value: &'r Value,
    steps: &[SlotStep],
    under: Option<&'static str>,
    out: &mut Vec<(&'r Value, Vec<SlotStep>, Option<&'static str>)>,
) {
    let with = |step: SlotStep| {
        let mut steps = steps.to_vec();
        steps.push(step);
        steps
    };
    match (key, value) {
        ("properties", Value::Object(properties)) => out.extend(
            properties
                .iter()
                .map(|(name, schema)| (schema, with(SlotStep::Key(name.clone())), under)),
        ),
        ("items", schema) => out.push((schema, with(SlotStep::Items), under)),
        ("prefixItems", Value::Array(schemas)) => out.extend(
            schemas
                .iter()
                .enumerate()
                .map(|(at, schema)| (schema, with(SlotStep::Index(at)), under)),
        ),
        (key, Value::Array(schemas)) if SCHEMA_LISTS.contains(&key) => {
            out.extend(schemas.iter().map(|schema| (schema, steps.to_vec(), under)));
        }
        (key, schema) => {
            if let Some(&keyword) = UNSUPPORTED_ONE.iter().find(|keyword| **keyword == key) {
                out.push((schema, steps.to_vec(), under.or(Some(keyword))));
            } else if let (Some(&keyword), Value::Object(schemas)) = (
                UNSUPPORTED_MAPS.iter().find(|keyword| **keyword == key),
                schema,
            ) {
                let under = under.or(Some(keyword));
                out.extend(
                    schemas
                        .values()
                        .map(|schema| (schema, steps.to_vec(), under)),
                );
            }
        }
    }
}

/// Charges `steps` to the component's `budget` and to the catalog's `total`.
fn spend(budget: &mut Budget<'_>, total: &mut usize, steps: usize) -> Result<(), Error> {
    budget.spent = budget.spent.saturating_add(steps);
    *total = total.saturating_add(steps);
    if budget.spent > MAX_ENTRY_EXPANSION {
        return Err(entry_too_large(budget.name));
    }
    if *total > MAX_CATALOG_EXPANSION {
        return Err(catalog_too_large());
    }
    Ok(())
}

/// The positions `found` under a `$ref` target, seen from the `$ref` at `at`.
fn compose<V: Visitor>(
    at: &[SlotStep],
    under: Option<&'static str>,
    found: &[Placed<V::Leaf>],
    budget: &mut Budget<'_>,
    total: &mut usize,
) -> Result<Vec<Placed<V::Leaf>>, Error> {
    if let (Some(keyword), false) = (under, found.is_empty()) {
        return match V::REFUSES {
            Some(what) => Err(unsupported(budget.name, what, keyword)),
            None => Ok(Vec::new()),
        };
    }
    let mut placed = Vec::with_capacity(found.len());
    for inner in found {
        spend(budget, total, at.len() + inner.steps.len() + 1)?;
        let mut steps = at.to_vec();
        steps.extend(inner.steps.iter().cloned());
        placed.push(V::place(steps, inner.leaf.clone()));
    }
    Ok(placed)
}

/// The component's positions, each once, without the envelope `id`, which holds none.
fn finish<L: Clone + Eq + Hash>(found: Vec<Placed<L>>) -> Vec<Placed<L>> {
    let envelope = [SlotStep::Key("id".to_owned())];
    let mut seen = HashSet::new();
    found
        .into_iter()
        .filter(|placed| placed.steps != envelope && seen.insert(placed.clone()))
        .collect()
}

/// The entry `reference` lands in, else the reference itself.
fn entry_name(reference: &str) -> String {
    RefPointer::of(reference)
        .and_then(|pointer| pointer.entry().map(|(_, name)| name.to_owned()))
        .unwrap_or_else(|| reference.to_owned())
}

fn address(value: &Value) -> *const Value {
    std::ptr::from_ref(value)
}

fn unsupported(component: &str, what: &'static str, keyword: &'static str) -> Error {
    malformed(reason![
        "Component '",
        Quoted::new(component),
        "' has a ",
        what,
        " under unsupported keyword '",
        keyword,
        "'",
    ])
}

fn malformed(reason: crate::quoted::Reason) -> Error {
    MalformedCatalogSnafu { reason }.build().into()
}
