//! Complete decisions: one edge per announcement plan, none for cancelling.
use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::state::ZoneKind;
use crate::{PuzzleCard, PuzzleSetup, SimulationDecision};
use vizier_core::MatchId;

const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FIREBALL: &str = "aa7714b0-2bfb-458a-8ebf-37ec2c53383e";
const ATOG: &str = "3095f2cf-05c3-4381-929f-c526b6fc30a7";
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const SOL_RING: &str = "6ad8011d-3471-4369-9d68-b264cc027487";

fn puzzle(cards: &[(&str, ZoneKind)], life: [i64; 2]) -> HypotheticalPosition {
    let pack = crate::game::test_support::supported_playtest_pack();
    let cards = cards
        .iter()
        .map(|(oracle, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone: *zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([69; 16]),
        [70; 32],
        pack,
        &PuzzleSetup { life, cards },
    )
    .unwrap();
    let mut position = HypotheticalPosition::new(engine, 0, BTreeMap::new());
    position.planning_certified = true;
    position
}

/// The shape of a decision: how many steps of each kind it takes, as a
/// sortable string.
/// A decision's steps by kind, with how many sources its payment activates.
fn kinds(decision: &SimulationDecision) -> String {
    decision
        .steps
        .iter()
        .map(|step| match &step.kind {
            SimulationActionKind::Pay(selection) => format!("pay {}", selection.sources.len()),
            kind => format!("{:?}", std::mem::discriminant(kind)),
        })
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn fireball_announcements_are_one_edge_per_x_targets_and_source_multiset() {
    let root = puzzle(
        &[
            (MOUNTAIN, ZoneKind::Battlefield),
            (MOUNTAIN, ZoneKind::Battlefield),
            (MOUNTAIN, ZoneKind::Battlefield),
            (MOUNTAIN, ZoneKind::Battlefield),
            (FIREBALL, ZoneKind::Hand),
        ],
        [20, 6],
    );
    let decisions = root.decisions(256, 100_000).unwrap();
    assert!(decisions.complete && decisions.exhaustive);
    let casts = decisions
        .edges
        .iter()
        .filter(|edge| matches!(edge.decision.steps[0].kind, SimulationActionKind::Cast(_)))
        .collect::<Vec<_>>();
    // X from 0 to 3 and four target selections each (any subset of the two
    // players), with exactly one payment over the four identical Mountains
    // per plan. Fireball costs {1} more for each target beyond the first, so
    // X=3 at both players needs a fifth Mountain: 15 plans, none cancelling.
    assert_eq!(
        casts.len(),
        15,
        "{:?}",
        casts.iter().map(|e| &e.decision).collect::<Vec<_>>()
    );
    for edge in &casts {
        assert!(!edge.position.as_ref().unwrap().announcement_pending());
        assert_eq!(
            edge.position
                .as_ref()
                .unwrap()
                .observe(PlayerId(1))
                .stack
                .len(),
            1
        );
        assert!(edge.decision.steps.iter().all(|step| !matches!(
            step.kind,
            SimulationActionKind::CancelPayment
                | SimulationActionKind::CancelTarget
                | SimulationActionKind::CancelChoice
        )));
        assert!(matches!(
            edge.decision.steps.last().unwrap().kind,
            SimulationActionKind::Pay(_)
        ));
    }
    let shapes = casts
        .iter()
        .map(|edge| kinds(&edge.decision))
        .collect::<BTreeSet<_>>();
    assert_eq!(shapes.len(), 4, "one shape per X");
    // Pass is an edge of one step; a Mountain's standalone activation is
    // not, since paying with it is the same plan.
    assert!(decisions.edges.iter().any(|edge| {
        edge.decision.steps.len() == 1
            && matches!(edge.decision.steps[0].kind, SimulationActionKind::Pass)
    }));
    assert!(!decisions.edges.iter().any(|edge| {
        matches!(
            edge.decision.steps[0].kind,
            SimulationActionKind::ActivateMana { .. }
        )
    }));
}

#[test]
fn a_sacrifice_cost_is_one_edge_per_permanent() {
    let root = puzzle(
        &[
            (ATOG, ZoneKind::Battlefield),
            (ORNITHOPTER, ZoneKind::Battlefield),
            (SOL_RING, ZoneKind::Battlefield),
        ],
        [20, 9],
    );
    let decisions = root.decisions(64, 100_000).unwrap();
    let activations = decisions
        .edges
        .iter()
        .filter(|edge| {
            matches!(
                edge.decision.steps[0].kind,
                SimulationActionKind::ActivateAbility { .. }
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        activations.len(),
        2,
        "{:?}",
        activations.iter().map(|e| &e.decision).collect::<Vec<_>>()
    );
    // Sol Ring produces two mana, so its standalone activation stays an
    // edge: it may need to make mana before it is fed to the Atog.
    assert!(decisions.edges.iter().any(|edge| {
        matches!(
            edge.decision.steps[0].kind,
            SimulationActionKind::ActivateMana { .. }
        )
    }));
    for edge in activations {
        assert_eq!(edge.decision.steps.len(), 2);
        assert!(matches!(
            &edge.decision.steps[1].kind,
            SimulationActionKind::Pay(selection) if selection.sacrifices.len() == 1
        ));
        assert_eq!(
            edge.position
                .as_ref()
                .unwrap()
                .observe(PlayerId(1))
                .stack
                .len(),
            1
        );
    }
}

#[test]
fn a_pending_announcement_enumerates_its_completions() {
    let root = puzzle(
        &[
            (MOUNTAIN, ZoneKind::Battlefield),
            (MOUNTAIN, ZoneKind::Battlefield),
            (FIREBALL, ZoneKind::Hand),
        ],
        [20, 6],
    );
    let cast = root
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
        .unwrap();
    let SimulationTransition::Complete {
        position: pending, ..
    } = root.fork_after(&cast, 100_000).unwrap()
    else {
        panic!("cast fits the budget")
    };
    assert!(pending.announcement_pending());
    let decisions = pending.decisions(64, 100_000).unwrap();
    // X of 0 or 1 and four target selections each, less X=1 at both players,
    // which two Mountains cannot pay; every plan finishes the cast.
    assert_eq!(decisions.edges.len(), 7);
    assert!(decisions.edges.iter().all(|edge| {
        !edge.position.as_ref().unwrap().announcement_pending()
            && matches!(
                edge.decision.steps[0].kind,
                SimulationActionKind::ChooseVariables(_)
            )
    }));
}

const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const SINKHOLE: &str = "5a46ad2a-35b1-4dd5-b7c3-fec36b7c67ab";

#[test]
fn a_basic_source_targeted_on_the_stack_keeps_its_activation() {
    let root = puzzle(
        &[
            (SWAMP, ZoneKind::Battlefield),
            (SWAMP, ZoneKind::Battlefield),
            (MOUNTAIN, ZoneKind::Battlefield),
            (SINKHOLE, ZoneKind::Hand),
        ],
        [20, 20],
    );
    // No basic source has a standalone activation at a quiet window.
    assert!(
        !root
            .decisions(64, 100_000)
            .unwrap()
            .edges
            .iter()
            .any(|edge| {
                matches!(
                    edge.decision.steps[0].kind,
                    SimulationActionKind::ActivateMana { .. }
                )
            })
    );
    // Sinkhole at the Mountain: with it on the stack, the Mountain may still
    // be tapped in response.
    let decisions = root.decisions(64, 100_000).unwrap();
    let pending = decisions
        .edges
        .iter()
        .filter(|edge| matches!(edge.decision.steps[0].kind, SimulationActionKind::Cast(_)))
        .find(|edge| {
            let after = edge.position.as_ref().unwrap().observe(PlayerId(1));
            after.players[0].mana.red == 0
                && edge.decision.steps.iter().any(|step| {
                    matches!(
                        &step.kind,
                        SimulationActionKind::ChooseTarget(SimulationTarget::Card(_))
                    )
                })
                && after.stack.len() == 1
                && targets_red_source(edge.position.as_ref().unwrap())
        })
        .expect("a Sinkhole aimed at the Mountain");
    let responses = pending
        .position
        .as_ref()
        .unwrap()
        .decisions(64, 100_000)
        .unwrap();
    assert!(responses.edges.iter().any(|edge| {
        matches!(
            edge.decision.steps[0].kind,
            SimulationActionKind::ActivateMana { .. }
        )
    }));
}

/// Whether the spell on the stack targets a red source: activating that
/// source adds red mana.
fn targets_red_source(position: &HypotheticalPosition) -> bool {
    let view = position.observe(PlayerId(1));
    let Some(crate::VisibleTarget::Handle(handle)) = view.stack[0].targets.first() else {
        return false;
    };
    view.battlefield
        .iter()
        .find(|card| card.handle == *handle)
        .is_some_and(|card| {
            card.definition
                == crate::VisiblePermanentDefinition::Card(
                    position.engine.pack.id_for_oracle(MOUNTAIN).unwrap(),
                )
        })
}

/// A cancel answers a question the rules asked or it is not an edge at all.
///
/// An enumeration that starts an announcement and then cancels it produces a
/// decision that does nothing, which a search takes for free and repeats
/// forever: a real batch spent three thousand decisions on turn four playing
/// "cast, target, pay, cancel" over and over. The only decision that may
/// carry a cancel is a cancel alone, taken at a position whose announcement
/// the rules had already opened.
#[test]
fn a_decision_never_announces_and_then_takes_it_back() {
    let boards = [
        vec![
            (MOUNTAIN, ZoneKind::Battlefield),
            (MOUNTAIN, ZoneKind::Battlefield),
            (MOUNTAIN, ZoneKind::Battlefield),
            (FIREBALL, ZoneKind::Hand),
        ],
        vec![
            (MOUNTAIN, ZoneKind::Battlefield),
            (ATOG, ZoneKind::Battlefield),
            (ORNITHOPTER, ZoneKind::Battlefield),
            (SOL_RING, ZoneKind::Battlefield),
            (FIREBALL, ZoneKind::Hand),
        ],
        vec![
            (SOL_RING, ZoneKind::Battlefield),
            (ORNITHOPTER, ZoneKind::Hand),
        ],
    ];
    for cards in boards {
        let root = puzzle(&cards, [20, 20]);
        let decisions = root.decisions(256, 100_000).unwrap();
        assert!(
            !decisions.edges.is_empty(),
            "a position offered no decision"
        );
        for edge in &decisions.edges {
            let steps = &edge.decision.steps;
            let cancels = steps
                .iter()
                .filter(|step| {
                    matches!(
                        step.kind,
                        SimulationActionKind::CancelPayment
                            | SimulationActionKind::CancelTarget
                            | SimulationActionKind::CancelChoice
                    )
                })
                .count();
            assert!(
                cancels == 0 || steps.len() == 1,
                "a decision both announces and cancels: {}",
                kinds(&edge.decision)
            );
        }
    }
}

/// Two cards of one definition in hand are one card to play: whichever
/// goes, the other stays. Different cards stay different decisions.
#[test]
fn identical_cards_in_hand_are_one_decision() {
    let root = puzzle(
        &[
            (MOUNTAIN, ZoneKind::Hand),
            (MOUNTAIN, ZoneKind::Hand),
            (ORNITHOPTER, ZoneKind::Hand),
            (ORNITHOPTER, ZoneKind::Hand),
            (SOL_RING, ZoneKind::Hand),
            (MOUNTAIN, ZoneKind::Battlefield),
        ],
        [20, 20],
    );
    let decisions = root.decisions(256, 100_000).unwrap();
    assert!(decisions.complete && decisions.exhaustive);
    let first = |kind: fn(&SimulationActionKind) -> bool| {
        decisions
            .edges
            .iter()
            .filter(|edge| {
                edge.decision
                    .steps
                    .first()
                    .is_some_and(|step| kind(&step.kind))
            })
            .map(|edge| edge.decision.steps[0].kind.clone())
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(
        first(|kind| matches!(kind, SimulationActionKind::PlayLand(_))).len(),
        1
    );
    // One Ornithopter and one Sol Ring, which the Mountain can pay for.
    assert_eq!(
        first(|kind| matches!(kind, SimulationActionKind::Cast(_))).len(),
        2
    );
}
