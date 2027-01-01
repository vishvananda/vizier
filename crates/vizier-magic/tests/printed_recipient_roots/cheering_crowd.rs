//! The player whose first main began owns both the decision and the mana.
use crate::common::{advance_quietly, issued, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, MagicEventKind, ManaKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CROWD: &str = "e11839d5-99fe-4cc8-802e-be669ad274ee";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("cheering_crowd.jsonl"));
    let definition = pack.id_for_oracle(CROWD).unwrap();
    let mut cards = vec![PuzzleCard {
        definition,
        owner: A,
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 2,
        attached_to: None,
    }];
    for owner in [A, B] {
        for _ in 0..4 {
            cards.push(PuzzleCard {
                definition,
                owner,
                zone: ZoneKind::Library,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            });
        }
    }
    MagicEngine::new_puzzle(
        MatchId([81; 16]),
        [81; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn at_offer(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    for _ in 0..48 {
        let result = advance_quietly(game, id);
        // The pass can commit before the turn player's payment offer.
        assert!(matches!(
            result,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ));
        if let Some(choice) = game.pending_value_decision() {
            let flow = game.state().active_flow_context().unwrap();
            assert_eq!(flow.flow().turn.phase, PhaseKind::PrecombatMain);
            assert_eq!(flow.flow().turn.normal_turn_player, player);
            assert_eq!((choice.player, choice.authority), (player, player));
            assert_eq!(choice.candidates.len(), 2);
            assert!(choice.candidates.contains(&DecisionValue::Bool(true)));
            assert!(choice.candidates.contains(&DecisionValue::Bool(false)));
            return;
        }
        assert!(matches!(result, MagicOutcome::Committed(_)));
    }
    panic!("no payment offer");
}

fn check(game: &MagicEngine, actor: PlayerId, counters: i64, paid: bool) {
    let object = object_in(game, None, ZoneKind::Battlefield, CROWD);
    let current = game.current_characteristics(object).unwrap();
    assert_eq!(current.power.unwrap().get(), counters + 2);
    assert_eq!(current.toughness.unwrap().get(), counters + 2);
    let state = game.state();
    let instance = state.instances.get(state.root_game).unwrap();
    for player in [A, B] {
        let pool = &instance.players[&player].mana;
        assert!(pool.iter().all(|unit| unit.kind == ManaKind::Colorless));
        assert_eq!(
            pool.iter().map(|unit| unit.amount.get()).sum::<i64>(),
            if paid && player == actor { counters } else { 0 }
        );
    }
}

fn answer(game: &mut MagicEngine, player: PlayerId, paid: bool, previous: i64) -> u64 {
    let mut id = game.pending_command_id().unwrap().0;
    let choice = game.pending_value_decision().unwrap();
    assert_eq!((choice.player, choice.authority), (player, player));
    let command = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::Bool(paid),
    };
    let MagicOutcome::Committed(batch) = issued(game, &mut id, player, &command) else {
        panic!("payment answer did not finish resolution");
    };
    let mut placements = batch.events.iter().filter_map(|event| match &event.kind {
        MagicEventKind::ObjectCounterChanged { by, .. } => Some(*by),
        _ => None,
    });
    assert_eq!(placements.next(), paid.then_some(Some(player)));
    assert_eq!(placements.next(), None);
    let counters = previous + i64::from(paid);
    check(game, player, counters, paid);
    for viewer in [A, B] {
        check(&root(game, viewer).unwrap(), player, counters, paid);
    }
    id
}

#[test]
fn each_turn_player_owns_the_offer_and_the_counter_event() {
    let mut game = fixture();
    let mut id = 1;
    // The puzzle opens in A's main phase. B starts the next one.
    for (player, spectator, previous) in [(B, A, 2), (A, B, 3)] {
        at_offer(&mut game, &mut id, player);
        assert!(matches!(
            root(&game, spectator),
            Err(SimulationError::IncompleteKnowledge)
        ));
        for paid in [false, true] {
            let mut independent = root(&game, player).unwrap();
            answer(&mut independent, player, paid, previous);
        }
        id = answer(&mut game, player, true, previous);
    }
}
