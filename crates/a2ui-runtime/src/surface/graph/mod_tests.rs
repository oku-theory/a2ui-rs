use std::collections::BTreeSet;

use rstest::rstest;
use serde_json::{Map, Value};
use speculoos::prelude::*;

use super::oracle::{self, Item};
use super::*;
use crate::processor::ValidationRules;
use crate::processor::test_support::{column, surface, text};
use crate::surface::{Staged, Surface};

/// A deterministic random source: xorshift64.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number below `bound`.
    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % bound as u64).unwrap()
    }
}

/// A surface and the plain model of it the oracle checks.
struct World {
    surface: Surface,
    model: Vec<Item>,
}

/// One message: the components it sends (id, JSON, children) and the ids it removes.
struct Message {
    sent: Vec<Item>,
    removed: Vec<String>,
}

impl World {
    fn new() -> Self {
        Self {
            surface: surface(),
            model: Vec::new(),
        }
    }

    /// The model after `message`, as `Surface::commit` orders it.
    fn modelled(&self, message: &Message) -> Vec<Item> {
        let mut items: Vec<Item> = self
            .model
            .iter()
            .filter(|(id, _)| !message.removed.contains(id))
            .cloned()
            .collect();
        for (id, children) in &message.sent {
            match items.iter_mut().find(|(known, _)| known == id) {
                Some(item) => item.1.clone_from(children),
                None => items.push((id.clone(), children.clone())),
            }
        }
        items
    }

    fn staged(message: &Message) -> Staged {
        let components = message
            .sent
            .iter()
            .map(|(id, children)| {
                let json = if children.is_empty() {
                    text(id)
                } else {
                    let refs: Vec<&str> = children.iter().map(String::as_str).collect();
                    column(id, &refs)
                };
                let map: Map<String, Value> = json.as_object().unwrap().clone();
                (id.clone(), map)
            })
            .collect();
        Staged {
            components,
            removed: message.removed.clone(),
        }
    }

    /// Stages `message` against the graph; stores it when it passes.
    fn apply(&mut self, message: &Message, rules: ValidationRules) -> Result<(), Fault> {
        let staged = Self::staged(message);
        let edges: Vec<(&str, Vec<&str>)> = message
            .sent
            .iter()
            .map(|(id, children)| (id.as_str(), children.iter().map(String::as_str).collect()))
            .collect();
        let view = self.surface.view(&staged);
        let delta = self.surface.graph().stage(&view, &edges, rules)?;
        let next = self.modelled(message);
        self.surface.commit(staged, delta);
        self.model = next;
        Ok(())
    }
}

/// The first fault the oracle finds in the world after `message`, `None` when it passes.
fn expected(world: &World, message: &Message, rules: ValidationRules) -> Option<Fault> {
    oracle::check(&world.modelled(message), rules).err()
}

fn rules_of(bits: usize) -> ValidationRules {
    ValidationRules::strict()
        .allow_orphan_components(bits & 1 != 0)
        .allow_dangling_references(bits & 2 != 0)
        .allow_missing_root(bits & 4 != 0)
}

/// A random message over `pool`; its components list children near themselves.
fn random_message(rng: &mut Rng, world: &World, pool: &[String], step: usize) -> Message {
    let mut sent: Vec<Item> = Vec::new();
    if pool.len() > 50 && (step < 4 || rng.below(4) == 0) {
        // Lengthen the chain the prelude built at its far end, towards the depth limit.
        let at = 50 + rng.below(pool.len() - 51);
        sent.push((pool[at].clone(), vec![pool[at + 1].clone()]));
        sent.push((pool[at + 1].clone(), Vec::new()));
        return Message {
            sent,
            removed: Vec::new(),
        };
    }
    for _ in 0..=rng.below(4) {
        let at = rng.below(pool.len());
        let id = pool[at].clone();
        if sent.iter().any(|(known, _)| *known == id) {
            continue;
        }
        let mut children: Vec<String> = Vec::new();
        for _ in 0..rng.below(4) {
            let pick = match rng.below(3) {
                0 => (at + 1) % pool.len(),
                _ => rng.below(pool.len()),
            };
            if !children.contains(&pool[pick]) {
                children.push(pool[pick].clone());
            }
        }
        sent.push((id, children));
    }
    let removed = if rng.below(6) == 0 && !world.model.is_empty() {
        let (id, _) = &world.model[rng.below(world.model.len())];
        Some(id.clone())
            .filter(|id| sent.iter().all(|(known, _)| known != id))
            .into_iter()
            .collect()
    } else {
        Vec::new()
    };
    Message { sent, removed }
}

/// Runs `messages` random messages over `pool_size` ids and checks each against the oracle.
///
/// Returns the kinds of fault met (by variant name) and how many messages passed.
fn differential(
    seed: u64,
    pool_size: usize,
    prelude: usize,
    messages: usize,
) -> (BTreeSet<&'static str>, usize) {
    let mut rng = Rng(seed);
    let pool: Vec<String> = (0..pool_size)
        .map(|at| {
            if at == 0 {
                ROOT.to_owned()
            } else {
                format!("n{at}")
            }
        })
        .collect();
    let mut world = World::new();
    if prelude > 0 {
        let chain = Message {
            sent: (0..prelude)
                .map(|at| (pool[at].clone(), vec![pool[at + 1].clone()]))
                .chain(std::iter::once((pool[prelude].clone(), Vec::new())))
                .collect(),
            removed: Vec::new(),
        };
        world.apply(&chain, ValidationRules::strict()).unwrap();
    }
    let mut kinds = BTreeSet::new();
    let mut passed = 0;
    for step in 0..messages {
        let message = random_message(&mut rng, &world, &pool, step);
        let rules = rules_of(rng.below(8));
        let want = expected(&world, &message, rules);
        let got = world.apply(&message, rules).err();
        assert_that!(got).is_equal_to(&want);
        // Accepted or refused, the stored graph is the one a pass over the model builds.
        let rebuilt = oracle::rebuild(&world.model, &|id| world.surface.index.get(id).copied());
        assert_that!(world.surface.graph()).is_equal_to(&rebuilt);
        match &got {
            Some(fault) => {
                kinds.insert(match fault {
                    Fault::SelfReference { .. } => "self",
                    Fault::Dangling { .. } => "dangling",
                    Fault::Cycle { .. } => "cycle",
                    Fault::MissingRoot => "missing_root",
                    Fault::Unreachable { .. } => "unreachable",
                    Fault::TooDeep { .. } => "deep",
                });
            }
            None => passed += 1,
        }
    }
    (kinds, passed)
}

#[rstest]
#[case::small_pool(1, 8, 0)]
#[case::small_pool_again(2, 8, 0)]
#[case::mid_pool(3, 14, 0)]
#[case::mid_pool_again(4, 14, 0)]
fn graph_stage_random_messages_match_whole_surface_checks(
    #[case] seed: u64,
    #[case] pool: usize,
    #[case] prelude: usize,
) {
    let (_, passed) = differential(seed * 7919, pool, prelude, 3000);
    assert_that!(passed).is_greater_than(50);
}

#[test]
fn graph_stage_random_messages_meet_every_kind_of_fault() {
    let mut kinds = BTreeSet::new();
    for seed in 1..=6 {
        kinds.extend(differential(seed * 104_729, 10, 0, 3000).0);
        kinds.extend(differential(seed * 7_368_787, 60, 50, 3000).0);
    }
    let all: BTreeSet<&str> = [
        "self",
        "dangling",
        "cycle",
        "missing_root",
        "unreachable",
        "deep",
    ]
    .into_iter()
    .collect();
    assert_that!(kinds).is_equal_to(&all);
}

/// Work done by `n` one-component messages after a root listing `n` absent items.
fn append_work(n: usize, rules: ValidationRules) -> usize {
    let mut world = World::new();
    let names: Vec<String> = (0..n).map(|at| format!("item_{at}")).collect();
    let root = Message {
        sent: vec![(ROOT.to_owned(), names.clone())],
        removed: Vec::new(),
    };
    world.apply(&root, rules).unwrap();
    WORK.with(|work| work.set(0));
    for name in &names {
        let item = Message {
            sent: vec![(name.clone(), Vec::new())],
            removed: Vec::new(),
        };
        world.apply(&item, rules).unwrap();
    }
    WORK.with(std::cell::Cell::get)
}

/// Work done by `n` messages that each add a leaf and resend its parent in a binary tree, under
/// strict rules: every message leaves the surface whole.
fn tree_work(n: usize) -> usize {
    let mut world = World::new();
    let name = |at: usize| {
        if at == 0 {
            ROOT.to_owned()
        } else {
            format!("node_{at}")
        }
    };
    let leaf = Message {
        sent: vec![(ROOT.to_owned(), Vec::new())],
        removed: Vec::new(),
    };
    world.apply(&leaf, ValidationRules::strict()).unwrap();
    WORK.with(|work| work.set(0));
    for at in 1..n {
        let parent = (at - 1) / 2;
        let held: Vec<String> = (2 * parent + 1..=2 * parent + 2)
            .filter(|&child| child <= at)
            .map(name)
            .collect();
        let message = Message {
            sent: vec![(name(parent), held), (name(at), Vec::new())],
            removed: Vec::new(),
        };
        world.apply(&message, ValidationRules::strict()).unwrap();
    }
    WORK.with(std::cell::Cell::get)
}

#[test]
fn graph_stage_strict_tree_messages_cost_grows_linearly() {
    let small = tree_work(200);
    let large = tree_work(800);
    assert_that!(large).is_less_than_or_equal_to(small * 6);
}

#[rstest]
#[case::relaxed(ValidationRules::strict().allow_orphan_components(true).allow_dangling_references(true).allow_missing_root(true))]
#[case::permissive(ValidationRules::permissive())]
fn graph_stage_one_component_messages_cost_grows_linearly(#[case] rules: ValidationRules) {
    let small = append_work(200, rules);
    let large = append_work(800, rules);
    // A pass over the whole surface per message would multiply the work by 16.
    assert_that!(large).is_less_than_or_equal_to(small * 6);
}

#[test]
fn graph_stage_removed_child_dangles_under_strict_rules_only() {
    let mut world = World::new();
    let both = Message {
        sent: vec![
            (ROOT.to_owned(), vec!["a".to_owned()]),
            ("a".to_owned(), vec![]),
        ],
        removed: Vec::new(),
    };
    world.apply(&both, ValidationRules::strict()).unwrap();
    let remove = Message {
        sent: Vec::new(),
        removed: vec!["a".to_owned()],
    };
    let strict = world.apply(&remove, ValidationRules::strict());
    assert_that!(strict).is_equal_to(Err(Fault::Dangling {
        parent: ROOT.to_owned(),
        child: "a".to_owned(),
    }));
    let relaxed = ValidationRules::strict().allow_dangling_references(true);
    assert_that!(world.apply(&remove, relaxed)).is_ok();
    assert_that!(world.surface.component("a")).is_none();
    let again = Message {
        sent: vec![("a".to_owned(), vec![])],
        removed: Vec::new(),
    };
    assert_that!(world.apply(&again, ValidationRules::strict())).is_ok();
}

#[test]
fn graph_stage_removed_parent_orphans_its_children() {
    let mut world = World::new();
    let tree = Message {
        sent: vec![
            (ROOT.to_owned(), vec!["a".to_owned()]),
            ("a".to_owned(), vec!["b".to_owned()]),
            ("b".to_owned(), vec![]),
        ],
        removed: Vec::new(),
    };
    world.apply(&tree, ValidationRules::strict()).unwrap();
    let remove = Message {
        sent: vec![(ROOT.to_owned(), vec![])],
        removed: vec!["a".to_owned()],
    };
    let strict = world.apply(&remove, ValidationRules::strict());
    assert_that!(strict).is_equal_to(Err(Fault::Unreachable { id: "b".to_owned() }));
    let relaxed = ValidationRules::strict().allow_orphan_components(true);
    assert_that!(world.apply(&remove, relaxed)).is_ok();
    assert_that!(world.surface.graph().was_reached("b")).is_false();
    let reattach = Message {
        sent: vec![(ROOT.to_owned(), vec!["b".to_owned()])],
        removed: Vec::new(),
    };
    assert_that!(world.apply(&reattach, ValidationRules::strict())).is_ok();
    assert_that!(world.surface.graph().was_reached("b")).is_true();
}

#[test]
fn graph_stage_parents_are_keyed_by_ids_no_component_has() {
    let mut world = World::new();
    let relaxed = ValidationRules::permissive();
    let root = Message {
        sent: vec![(ROOT.to_owned(), vec!["later".to_owned()])],
        removed: Vec::new(),
    };
    world.apply(&root, relaxed).unwrap();
    let held: Vec<u64> = world.surface.graph().parents["later"]
        .keys()
        .copied()
        .collect();
    assert_that!(held).is_equal_to(vec![0]);
    let arrives = Message {
        sent: vec![("later".to_owned(), vec![])],
        removed: Vec::new(),
    };
    world.apply(&arrives, relaxed).unwrap();
    assert_that!(world.surface.graph().was_reached("later")).is_true();
}

#[test]
fn graph_stage_reappearing_id_takes_a_later_position() {
    let mut world = World::new();
    let first = Message {
        sent: vec![("x".to_owned(), vec![]), ("y".to_owned(), vec![])],
        removed: Vec::new(),
    };
    let relaxed = ValidationRules::permissive();
    world.apply(&first, relaxed).unwrap();
    let swap = Message {
        sent: Vec::new(),
        removed: vec!["x".to_owned()],
    };
    world.apply(&swap, relaxed).unwrap();
    let back = Message {
        sent: vec![("x".to_owned(), vec![])],
        removed: Vec::new(),
    };
    world.apply(&back, relaxed).unwrap();
    let order: Vec<&str> = world
        .surface
        .components()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_that!(order).is_equal_to(vec!["y", "x"]);
}
