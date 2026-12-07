//! A turn objective decides a position once its turn has passed.
use std::collections::BTreeMap;

use super::*;
use crate::bot_search::{
    DecisionPosition, ObjectivePosition, SearchPosition, SearchScore, SearchTransition,
    TurnObjective,
};
use crate::state::ZoneKind;
use crate::{PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;

const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

/// Each player controls a Mountain and has an empty library.
fn start() -> HypotheticalPosition {
    let pack = crate::game::test_support::supported_playtest_pack();
    let mountain = |owner| PuzzleCard {
        definition: pack.id_for_oracle(MOUNTAIN).unwrap(),
        owner: PlayerId(owner),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![mountain(1), mountain(2)],
    };
    let engine = MagicEngine::new_puzzle(MatchId([63; 16]), [64; 32], pack, &setup).unwrap();
    HypotheticalPosition::new(engine, 0, BTreeMap::new())
}

/// Both players pass until the position is decided for `player`.
fn passes_until_decided(mut world: ObjectivePosition, player: PlayerId) -> Option<SearchScore> {
    for _ in 0..64 {
        if let Some(score) = world.terminal_score(player) {
            return Some(score);
        }
        let pass = crate::SimulationDecision {
            steps: vec![SimulationAction {
                player: world.actor(),
                kind: SimulationActionKind::Pass,
            }],
        };
        world = match world.fork_after(&pass, 100_000).unwrap() {
            SearchTransition::Complete { position, .. } => position,
            SearchTransition::WorkLimit { .. } | SearchTransition::Illegal { .. } => {
                panic!("a pass fits the budget")
            }
        };
    }
    None
}

#[test]
fn turn_objective_ends_the_game_once_its_turn_has_passed() {
    let objective = Some(TurnObjective {
        player: PlayerId(1),
        last_turn: 1,
    });
    let world = ObjectivePosition::new(DecisionPosition::new(start()), objective);
    assert_eq!(world.terminal_score(PlayerId(1)), None);
    assert_eq!(
        passes_until_decided(world.clone(), PlayerId(1)),
        Some(SearchScore::LOSS)
    );
    assert_eq!(
        passes_until_decided(world, PlayerId(2)),
        Some(SearchScore::WIN)
    );
    // Without the objective the rules decide: player two draws from an
    // empty library on turn 2, and player one wins after the deadline.
    let plain = ObjectivePosition::new(DecisionPosition::new(start()), None);
    assert_eq!(
        passes_until_decided(plain, PlayerId(1)),
        Some(SearchScore::WIN)
    );
}
