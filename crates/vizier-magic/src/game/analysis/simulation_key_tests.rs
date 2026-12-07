//! The transposition key merges positions the rules cannot tell apart and
//! nothing else: identical cards are interchangeable, the order of
//! independent decisions does not matter, and every pair of positions with
//! one key offers the same decisions to the same successors.
use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::state::ZoneKind;
use crate::{PuzzleCard, PuzzleSetup, SimulationDecision};
use vizier_core::{Hash256, MatchId};

const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FIREBALL: &str = "aa7714b0-2bfb-458a-8ebf-37ec2c53383e";
const SOL_RING: &str = "6ad8011d-3471-4369-9d68-b264cc027487";
const LIGHTNING_BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const DARK_RITUAL: &str = "53f7c868-b03e-4fc2-8dcf-a75bbfa3272b";
const ICY_MANIPULATOR: &str = "3608f1f7-8dc5-4dd1-ae91-c830e1de9529";
const TRISKELION: &str = "74f67dcf-5afb-45aa-8d4b-3cdb23f6f2a1";
const WALL_OF_STONE: &str = "cd4cadb4-3156-49bd-b36e-12ba5c85938b";
const STEP_WORK: u32 = 4_096;

fn puzzle(cards: &[(&str, u32, ZoneKind)], life: [i64; 2]) -> HypotheticalPosition {
    let cards: Vec<_> = cards
        .iter()
        .map(|(oracle, owner, zone)| (*oracle, *owner, *zone, 0))
        .collect();
    puzzle_with_counters(&cards, life)
}

fn puzzle_with_counters(
    cards: &[(&str, u32, ZoneKind, u32)],
    life: [i64; 2],
) -> HypotheticalPosition {
    let pack = crate::game::test_support::supported_playtest_pack();
    let cards = cards
        .iter()
        .map(|(oracle, owner, zone, counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(*owner),
            zone: *zone,
            tapped: false,
            plus_one_counters: *counters,
            attached_to: None,
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([71; 16]),
        [72; 32],
        pack,
        &PuzzleSetup { life, cards },
    )
    .unwrap();
    HypotheticalPosition::new(engine, 0, BTreeMap::new())
}

/// The shape of a decision: the kinds of its steps, without the handles,
/// which are numbered per position.
fn shape(decision: &SimulationDecision) -> String {
    decision
        .steps
        .iter()
        .map(|step| {
            let kind = format!("{:?}", step.kind);
            kind.split(['(', ' ']).next().unwrap_or_default().to_owned()
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Every position within `depth` decisions of the root, with the decision
/// shapes that led there.
fn explore(root: &HypotheticalPosition, depth: usize) -> Vec<(Vec<String>, HypotheticalPosition)> {
    explore_matching(root, &vec![""; depth])
}

/// Every position reached by decisions whose shapes start with the given
/// prefixes, one per step, with the decision shapes that led there.
fn explore_matching(
    root: &HypotheticalPosition,
    pattern: &[&str],
) -> Vec<(Vec<String>, HypotheticalPosition)> {
    let mut found = vec![(Vec::new(), root.clone())];
    let mut frontier = vec![(Vec::new(), root.clone())];
    for wanted in pattern {
        let mut next = Vec::new();
        for (path, position) in &frontier {
            if position.terminal().is_some() {
                continue;
            }
            for edge in position.decisions(64, STEP_WORK).unwrap().edges {
                let shape = shape(&edge.decision);
                if !shape.starts_with(wanted) {
                    continue;
                }
                let (reached, _) = edge.reached(position, STEP_WORK).unwrap().unwrap();
                let mut path = path.clone();
                path.push(shape);
                next.push((path, reached));
            }
        }
        found.extend(next.iter().cloned());
        frontier = next;
    }
    found
}

/// What a position offers: each decision's shape with the key it reaches
/// and the position there, sorted, so two positions compare without object
/// identities.
fn offered(position: &HypotheticalPosition) -> Vec<(String, Hash256, HypotheticalPosition)> {
    if position.terminal().is_some() {
        return Vec::new();
    }
    let mut offers: Vec<_> = position
        .decisions(64, STEP_WORK)
        .unwrap()
        .edges
        .into_iter()
        .map(|edge| {
            let (reached, _) = edge.reached(position, STEP_WORK).unwrap().unwrap();
            (shape(&edge.decision), reached.transposition_key(), reached)
        })
        .collect();
    offers.sort_by(|left, right| (&left.0, left.1).cmp(&(&right.0, right.1)));
    offers
}

/// The first lines two positions' key traces disagree on, with context.
fn trace_difference(left: &HypotheticalPosition, right: &HypotheticalPosition) -> String {
    let (left, right) = (left.rules_key_trace(), right.rules_key_trace());
    let mut lines = Vec::new();
    for (index, (line, other)) in left.iter().zip(right.iter()).enumerate() {
        if line != other {
            let section = left[..index]
                .iter()
                .rposition(|line| line.starts_with('#'))
                .map_or("", |at| left[at].as_str());
            lines.push(format!(
                "[{index}] in {section} after {}: {line} vs {other}",
                left[index.saturating_sub(4)..index].join(" | ")
            ));
            if lines.len() >= 8 {
                break;
            }
        }
    }
    lines.join("\n")
}

/// The stack of a position, top last, for a failure message.
fn stack_text(position: &HypotheticalPosition) -> String {
    let view = position.observe(PlayerId(1));
    let stack: Vec<String> = view
        .stack
        .iter()
        .map(|object| {
            format!(
                "{:?} by p{} targets {:?} source {:?}",
                object.definition, object.controller.0, object.targets, object.source
            )
        })
        .collect();
    format!(
        "{:?}/{:?} stack [{}] life {:?}",
        view.turn.phase,
        view.turn.step,
        stack.join("; "),
        view.players
            .iter()
            .map(|player| player.life)
            .collect::<Vec<_>>()
    )
}

/// Positions sharing a key offer the same decisions to the same keys: one
/// step of bisimulation, which by induction over the explored graph makes
/// the key sound for every continuation searched from it.
fn assert_bisimilar(positions: &[(Vec<String>, HypotheticalPosition)]) -> usize {
    let mut groups: BTreeMap<Hash256, Vec<&(Vec<String>, HypotheticalPosition)>> = BTreeMap::new();
    for entry in positions {
        groups
            .entry(entry.1.transposition_key())
            .or_default()
            .push(entry);
    }
    let mut merged = 0;
    for members in groups.values() {
        let first = offered(&members[0].1);
        assert_eq!(members[0].1.actor(), members[0].1.actor());
        for member in &members[1..] {
            merged += 1;
            assert_eq!(member.1.actor(), members[0].1.actor());
            let other = offered(&member.1);
            if other.len() == first.len()
                && let Some((offer, second)) = first
                    .iter()
                    .zip(other.iter())
                    .find(|(offer, other)| (&offer.0, offer.1) != (&other.0, other.1))
            {
                panic!(
                    "{:?} and {:?} share a key but differ:\n{}\n{}\nfirst differing successor {} vs {}:\n{}",
                    members[0].0,
                    member.0,
                    stack_text(&members[0].1),
                    stack_text(&member.1),
                    offer.0,
                    second.0,
                    trace_difference(&offer.2, &second.2),
                );
            }
            assert_eq!(
                other.len(),
                first.len(),
                "{:?} and {:?} share a key but offer different counts",
                members[0].0,
                member.0
            );
        }
    }
    merged
}

#[test]
fn identical_permanents_are_interchangeable() {
    // Two Sol Rings and a Mountain: tapping either Ring reaches one
    // position, and two taps reach one of three, whichever Ring: both
    // Rings in either order, or a Ring and the Mountain in one order or the
    // other, which float the same mana in the order a payment spends it.
    let root = puzzle(
        &[
            (SOL_RING, 1, ZoneKind::Battlefield),
            (SOL_RING, 1, ZoneKind::Battlefield),
            (MOUNTAIN, 1, ZoneKind::Battlefield),
            (FIREBALL, 1, ZoneKind::Hand),
        ],
        [20, 20],
    );
    let positions = explore(&root, 2);
    let distinct = |length: usize| {
        positions
            .iter()
            .filter(|(path, _)| {
                path.len() == length && path.iter().all(|shape| shape == "ActivateMana")
            })
            .map(|(_, position)| position.transposition_key())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    };
    // Ring, Ring, Mountain; then Ring+Ring, Ring then Mountain, or
    // Mountain then Ring.
    assert_eq!(distinct(1), 2);
    assert_eq!(distinct(2), 3);
    assert!(assert_bisimilar(&positions) >= 5);
}

#[test]
fn positions_with_one_key_offer_the_same_continuations() {
    // Bolt and Ritual in hand, with overpayment floating mana for the other:
    // every position within four decisions is bisimilar to every other with
    // its key.
    let root = puzzle(
        &[
            (MOUNTAIN, 1, ZoneKind::Battlefield),
            (SWAMP, 1, ZoneKind::Battlefield),
            (LIGHTNING_BOLT, 1, ZoneKind::Hand),
            (DARK_RITUAL, 1, ZoneKind::Hand),
        ],
        [20, 20],
    );
    let positions = explore(&root, 4);
    assert!(positions.len() > 40, "{}", positions.len());
    assert_bisimilar(&positions);
}

/// Every memo hit across forks and mutations agrees with a fresh
/// derivation: the epoch renews wherever the state changes.
#[test]
fn memos_agree_with_fresh_derivations_across_forks() {
    let _verification = crate::state::MemoVerification::enter();
    let root = puzzle(
        &[
            (MOUNTAIN, 1, ZoneKind::Battlefield),
            (SWAMP, 1, ZoneKind::Battlefield),
            (SOL_RING, 1, ZoneKind::Battlefield),
            (LIGHTNING_BOLT, 1, ZoneKind::Hand),
            (DARK_RITUAL, 1, ZoneKind::Hand),
            (FIREBALL, 1, ZoneKind::Hand),
        ],
        [20, 20],
    );
    let positions = explore(&root, 3);
    assert!(positions.len() > 40, "{}", positions.len());
    for (_, position) in &positions {
        let _ = position.transposition_key();
        let _ = position.observe_for_evaluation(PlayerId(1));
    }
}

#[test]
fn resolved_abilities_in_either_order_reach_one_key() {
    // Icy Manipulator taps the Wall and Triskelion pings the opponent, each
    // activated and resolved: whichever went first, the board is the same,
    // and the snapshots the resolved abilities left behind are history the
    // rules cannot read, so the keys must agree.
    let root = puzzle_with_counters(
        &[
            (MOUNTAIN, 1, ZoneKind::Battlefield, 0),
            (ICY_MANIPULATOR, 1, ZoneKind::Battlefield, 0),
            (TRISKELION, 1, ZoneKind::Battlefield, 3),
            (WALL_OF_STONE, 2, ZoneKind::Battlefield, 0),
        ],
        [20, 7],
    );
    // Each ability resolves after both players pass.
    let positions = explore_matching(
        &root,
        &[
            "ActivateAbility",
            "Pass",
            "Pass",
            "ActivateAbility",
            "Pass",
            "Pass",
        ],
    );
    let settled: Vec<_> = positions
        .iter()
        .filter(|(path, _)| path.len() == 6)
        .collect();
    let keys: BTreeSet<Hash256> = settled
        .iter()
        .map(|(_, position)| position.transposition_key())
        .collect();
    assert!(
        settled.len() >= 8 && keys.len() * 3 <= settled.len() * 2,
        "{} settled positions, {} keys",
        settled.len(),
        keys.len()
    );
    assert_bisimilar(&positions);
}

#[test]
fn floating_mana_in_either_order_is_two_positions() {
    // A Mountain and a Sol Ring tapped in either order float the same mana
    // in a different order, and a payment spends floating mana in order:
    // Icy Manipulator's {1} takes the Mountain's red from one pool and the
    // Ring's colorless from the other. Positions merged under one key have
    // to offer the same continuations, so the pool's order is keyed.
    let root = puzzle(
        &[
            (MOUNTAIN, 1, ZoneKind::Battlefield),
            (SOL_RING, 1, ZoneKind::Battlefield),
            (ICY_MANIPULATOR, 1, ZoneKind::Battlefield),
            (WALL_OF_STONE, 2, ZoneKind::Battlefield),
        ],
        [20, 20],
    );
    let positions = explore_matching(&root, &["ActivateMana", "ActivateMana", "ActivateAbility"]);
    assert_bisimilar(&positions);
}

/// Every decision, handles and all, reaches the same key from every
/// position under one key: a key and a decision name one successor, which
/// is what lets a search file the successor's key under them.
fn assert_decisions_agree(positions: &[(Vec<String>, HypotheticalPosition)]) -> usize {
    let mut first: BTreeMap<Hash256, BTreeMap<String, Hash256>> = BTreeMap::new();
    let mut compared = 0;
    for (path, position) in positions {
        if position.terminal().is_some() {
            continue;
        }
        let reached: BTreeMap<String, Hash256> = position
            .decisions(64, STEP_WORK)
            .unwrap()
            .edges
            .into_iter()
            .map(|edge| {
                let (child, _) = edge.reached(position, STEP_WORK).unwrap().unwrap();
                (format!("{:?}", edge.decision), child.transposition_key())
            })
            .collect();
        match first.entry(position.transposition_key()) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(reached);
            }
            std::collections::btree_map::Entry::Occupied(entry) => {
                compared += 1;
                assert_eq!(entry.get(), &reached, "{path:?} names another successor");
            }
        }
    }
    compared
}

#[test]
fn a_key_and_a_decision_name_one_successor() {
    let root = puzzle(
        &[
            (SOL_RING, 1, ZoneKind::Battlefield),
            (SOL_RING, 1, ZoneKind::Battlefield),
            (MOUNTAIN, 1, ZoneKind::Battlefield),
            (SWAMP, 1, ZoneKind::Battlefield),
            (DARK_RITUAL, 1, ZoneKind::Hand),
            (FIREBALL, 1, ZoneKind::Hand),
        ],
        [20, 20],
    );
    assert!(assert_decisions_agree(&explore(&root, 3)) > 5);
}

#[test]
fn a_root_drops_its_history_as_the_positions_after_it_do() {
    // A search's commands drop the game's event history, so a root carrying
    // one would not be the position its state is inside a search: a loop
    // back to the root would not be seen, and a memo kept from one search to
    // the next would read one for the other. The root drops it too.
    let mut engine = *puzzle(
        &[
            (MOUNTAIN, 1, ZoneKind::Battlefield),
            (LIGHTNING_BOLT, 1, ZoneKind::Hand),
        ],
        [20, 20],
    )
    .engine;
    // A game played to this point: the first player passes.
    engine.execution_mode = crate::ExecutionMode::Checked;
    crate::game::test_support::Driver::new().pass_holder(&mut engine);
    assert!(!engine.batches.is_empty());
    let root = HypotheticalPosition::new(engine, 0, BTreeMap::new());
    assert!(root.engine.batches.is_empty(), "a root drops its history");
    for (_, position) in explore(&root, 2) {
        assert!(position.engine.batches.is_empty());
    }
}

/// A root binding to an earlier incarnation cannot stand for the object
/// currently on the battlefield. Compare both bindings on the resulting board.
#[test]
fn a_root_binding_to_an_object_made_anew_is_another_position() {
    let root = puzzle(&[(WALL_OF_STONE, 1, ZoneKind::Battlefield)], [20, 20]);
    let battlefield = root.engine.location(ZoneKind::Battlefield, None);
    let exile = root.engine.location(ZoneKind::Exile, None);
    let wall = root.engine.objects_in(battlefield)[0];
    let mut remade = (*root.engine).clone();
    for (from, to) in [(battlefield, exile), (exile, battlefield)] {
        let object = remade.objects_in(from)[0];
        let role = if to == battlefield {
            root.engine
                .state
                .objects()
                .get(wall)
                .expect("wall")
                .role
                .clone()
        } else {
            crate::state::ObjectRole::ZoneCard
        };
        let batch = remade
            .zone_batch(&[crate::state::ZoneChangeRequest::move_to(
                object,
                remade.state.active_game_id(),
                to,
                crate::state::RegionPlacement::Top,
                role,
            )])
            .expect("a move");
        let meta = crate::MagicCommandMeta {
            match_id: remade.match_id(),
            command_id: vizier_core::ClientCommandId(1),
            actor: vizier_core::ActorId(1),
            player: PlayerId(1),
            base_revision: remade.state.revision,
            origin: crate::CommandOrigin::Player,
        };
        assert!(matches!(
            remade.commit(
                meta,
                crate::state::RulesSource::Rule(crate::state::RuleTag(998)),
                vec![crate::state::MagicEventKind::ZoneChanged(batch)],
            ),
            crate::MagicOutcome::Committed(_)
        ));
    }
    assert!(remade.state.objects().get(wall).is_none(), "made anew");
    let new_wall = remade.objects_in(battlefield)[0];
    assert_ne!(new_wall, wall);
    let bound = |object| {
        HypotheticalPosition::new(
            remade.clone(),
            0,
            BTreeMap::from([(AnalysisHandle(1), object)]),
        )
    };
    let stale = bound(wall);
    let current = bound(new_wall);
    assert_eq!(stale.rules_key(), current.rules_key(), "one board");
    assert_ne!(stale.transposition_key(), current.transposition_key());
}
