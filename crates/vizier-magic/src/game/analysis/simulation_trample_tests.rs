//! Combat damage enumeration assigns lethal damage before trampling over.
use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::state::{PhaseKind, StepKind, ZoneKind};
use crate::{BlockAssignment, PuzzleCard, PuzzleSetup, SimulationTarget};
use vizier_core::MatchId;

const WAR_MAMMOTH: &str = "b2a8fcf9-2ec2-40a9-9955-90f8605b11a3";

/// A 3/3 trampler blocked by a 2/2, at the attacker's damage assignment.
fn blocked_trampler() -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = |oracle: &str, owner| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PlayerId(owner),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![card(WAR_MAMMOTH, 1), card(BEARS, 2)],
    };
    let mut live = MagicEngine::new_puzzle(MatchId([61; 16]), [62; 32], pack, &setup).unwrap();
    timing::reach(
        &mut live,
        1,
        PhaseKind::Combat,
        Some(StepKind::DeclareAttackers),
    );
    let creature = |live: &MagicEngine, player| {
        live.creatures()
            .into_iter()
            .find(|object| live.controller(*object) == Some(PlayerId(player)))
            .unwrap()
    };
    let attacker = creature(&live, 1);
    let blocker = creature(&live, 2);
    super::super::simulation_stack_root::submit(
        &mut live,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    )
    .unwrap();
    timing::reach(
        &mut live,
        1,
        PhaseKind::Combat,
        Some(StepKind::DeclareBlockers),
    );
    super::super::simulation_stack_root::submit(
        &mut live,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    )
    .unwrap();
    timing::reach(
        &mut live,
        1,
        PhaseKind::Combat,
        Some(StepKind::CombatDamage),
    );
    live
}

#[test]
fn simulation_damage_enumerates_only_lethal_first_trample_splits() {
    let position = HypotheticalPosition::new(blocked_trampler(), 0, BTreeMap::new());
    assert_eq!(position.actor(), PlayerId(1));
    let actions = position.legal_actions(64).unwrap();
    assert!(actions.complete);
    let splits = actions
        .actions
        .iter()
        .map(|action| {
            let SimulationActionKind::Damage(choices) = &action.kind else {
                panic!("damage assignment, not {:?}", action.kind);
            };
            let amount = |player: bool| {
                choices
                    .iter()
                    .filter(|choice| matches!(choice.target, SimulationTarget::Player(_)) == player)
                    .map(|choice| choice.amount)
                    .sum::<i64>()
            };
            (amount(false), amount(true))
        })
        .collect::<BTreeSet<_>>();
    // Lethal damage to the blocker comes first; the rest may trample over.
    // A split that leaves the blocker below lethal while damaging the player
    // is not offered, because production rejects it.
    assert_eq!(splits, BTreeSet::from([(2, 1), (3, 0)]));
    for action in &actions.actions {
        assert!(matches!(
            position.fork_after(action, 100_000).unwrap(),
            SimulationTransition::Complete { .. }
        ));
    }
}
