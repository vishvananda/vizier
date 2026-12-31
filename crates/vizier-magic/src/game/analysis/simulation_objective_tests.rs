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
fn turn_objective_preserves_search_keys_and_action_prefixes() {
    let objective = Some(TurnObjective {
        player: PlayerId(1),
        last_turn: 1,
    });
    let pack = crate::game::test_support::supported_playtest_pack();
    let root = crate::bench_boards::position(&pack, "t25");
    // Settling announcements files a canonical key for the result.
    // Use local ordering here so the list remains eligible for slicing.
    let decision = DecisionPosition::new(root.clone()).with_quick_order();
    let world = ObjectivePosition::new(decision.clone(), objective);
    let local = decision.fast_transposition_key();
    assert_eq!(world.fast_transposition_key(), local);

    let full = world.legal_actions(16).unwrap();
    assert!(full.actions.len() > 1);
    let first = world.legal_actions(1).unwrap();
    let (count, tail) = world.legal_actions_after(1, 16).unwrap().unwrap();
    assert_eq!(count, full.actions.len());
    assert_eq!(first.actions, full.actions[..1]);
    assert_eq!(tail.actions, full.actions[1..]);
    assert_eq!(tail.complete, full.complete);
    assert_eq!(tail.enumeration_complete, full.enumeration_complete);

    // Once a canonical key has been filed, the action memo owns the list.
    assert_eq!(world.transposition_key(), decision.transposition_key());
    assert!(world.legal_actions_after(1, 16).unwrap().is_none());
    let shared = DecisionPosition::new(root).sharing_memo(crate::bot_search::SearchMemo::default());
    let shared = ObjectivePosition::new(shared, objective);
    assert_eq!(shared.fast_transposition_key(), shared.transposition_key());
}

#[test]
fn paid_cast_preserves_taps_and_game_total_for_both_players() {
    use crate::state::{Happening, HistoryFactKind, PlayerTally};

    let pack = crate::game::test_support::supported_playtest_pack();
    let root = crate::bench_boards::position(&pack, "t25");
    let position = DecisionPosition::new(root);
    let cast = position
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| {
            matches!(action.steps[0].kind, SimulationActionKind::Cast(_))
                && action.steps.iter().any(|step| {
                    matches!(&step.kind, SimulationActionKind::Pay(payment) if payment.sources.len() == 2)
                })
        })
        .expect("two-source cast");
    let SearchTransition::Complete { position: next, .. } =
        position.fork_after(&cast, 4096).unwrap()
    else {
        panic!("legal paid spell");
    };
    for viewer in [PlayerId(1), PlayerId(2)] {
        let history = next.position().observe(viewer).history;
        let taps = history.iter().filter(|fact| {
            matches!(
                fact.kind,
                HistoryFactKind::Happened {
                    happening: Happening::Tapped,
                    ..
                }
            )
        });
        assert_eq!(taps.count(), 2);
        assert!(history.iter().any(|fact| {
            matches!(&fact.kind, HistoryFactKind::Tallied {
                player: PlayerId(1),
                tally: PlayerTally::SpellsCastInGame,
                amount,
            } if amount.get() == 1)
        }));
    }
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
