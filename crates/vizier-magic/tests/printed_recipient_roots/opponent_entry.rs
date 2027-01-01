//! Opponent control on reentry from a modal trigger (rules 400.7 and 608.2d).
use crate::common::{advance_quietly, issued, pass, region, submit, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, ModeId, PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

#[path = "opponent_entry/solkanar.rs"]
mod solkanar;
#[path = "opponent_entry/zuko.rs"]
mod zuko;

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

fn fixture(source: &str, oracle: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let card = |oracle, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(oracle, A, ZoneKind::Battlefield),
        card(CRAB, B, ZoneKind::Battlefield),
    ];
    for owner in [A, B] {
        cards.extend((0..5).map(|_| card(CRAB, owner, ZoneKind::Library)));
    }
    let game = MagicEngine::new_puzzle(
        MatchId([89; 16]),
        [89; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (game, 1)
}

fn life(game: &MagicEngine, player: PlayerId) -> i64 {
    game.state().active_instance().players[&player].life.get()
}

fn permanent(game: &MagicEngine, oracle: &str, controller: PlayerId, power: i64) -> ObjectId {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    assert_eq!(game.object_owner(object), Some(A));
    let current = game.current_characteristics(object).unwrap();
    assert_eq!(current.controller, Some(controller));
    assert_eq!(current.power.unwrap().get(), power);
    object
}

fn next_mode(game: &mut MagicEngine, id: &mut u64, player: PlayerId, phase: PhaseKind) {
    for _ in 0..80 {
        if let Some(mode) = game.pending_mode_decision() {
            let flow = game.state().active_flow_context().unwrap();
            let turn = &flow.flow().turn;
            assert_eq!(turn.phase, phase);
            assert_eq!(turn.normal_turn_player, player);
            assert_eq!(
                turn.step,
                (phase == PhaseKind::Ending).then_some(StepKind::End)
            );
            assert_eq!((mode.player, mode.authority), (player, player));
            assert_eq!((mode.minimum, mode.maximum), (1, 1));
            assert!(mode.choose_none().is_none());
            return;
        }
        let outcome = advance_quietly(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedModes(_)
            ),
            "advance to mode: {outcome:?}"
        );
    }
    panic!("no triggered mode")
}

fn answer(game: &mut MagicEngine, id: &mut u64, player: PlayerId, command: &MagicCommand) {
    let mut pending = game.pending_command_id().unwrap().0;
    let original = pending;
    let result = issued(game, &mut pending, player, command);
    assert!(
        matches!(
            result,
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ),
        "answer: {result:?}"
    );
    if original == *id {
        *id = pending;
    }
}

fn choose_mode(game: &mut MagicEngine, id: &mut u64, number: u32) {
    let mode = game.pending_mode_decision().unwrap();
    let command = mode.choose_modes(vec![ModeId(number)]).unwrap();
    answer(game, id, mode.player, &command);
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let outcome = pass(game, id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "resolve: {outcome:?}"
    );
}

fn player_answer(game: &mut MagicEngine, id: &mut u64, oracle: &str, power: i64, expected: i64) {
    assert_eq!(life(game, A), expected);
    let exiled = object_in(game, None, ZoneKind::Exile, oracle);
    assert_eq!(game.object_owner(exiled), Some(A));
    let question = game.pending_value_decision().unwrap();
    assert_eq!((question.player, question.authority), (A, A));
    assert_eq!(question.candidates, vec![DecisionValue::Player(B)]);
    let choose = |player| MagicCommand::ChooseValue {
        decision_id: question.id,
        decision_revision: question.expected_revision,
        value: DecisionValue::Player(player),
    };
    let mut denied = game.clone();
    let mut denied_id = denied.pending_command_id().unwrap().0;
    let before = denied.state().canonical_hash();
    assert!(matches!(
        submit(&mut denied, &mut denied_id, A, choose(A)),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(denied.state().canonical_hash(), before);
    answer(game, id, A, &choose(B));
    let returned = permanent(game, oracle, B, power);
    assert_ne!(exiled, returned);
    assert_eq!(life(game, A), expected);
    assert!(game.pending_value_decision().is_none());
}

/// The old source spends a mode and then leaves. Its next controller may
/// choose that same mode on the new permanent. Run both recipients' public
/// roots through the mode choice and the acting root through the scalar wait.
fn transfer(
    source: &str,
    oracle: &str,
    phase: PhaseKind,
    power: i64,
    after_second: [i64; 2],
    at_exile: i64,
    final_life: [i64; 2],
) {
    let (mut game, mut id) = fixture(source, oracle);
    for viewer in [A, B] {
        permanent(&root(&game, viewer).unwrap(), oracle, A, power);
    }
    next_mode(&mut game, &mut id, A, phase);
    choose_mode(&mut game, &mut id, 2);
    resolve(&mut game, &mut id);
    assert_eq!([life(&game, A), life(&game, B)], after_second);
    next_mode(&mut game, &mut id, A, phase);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let options = copy.pending_mode_decision().unwrap();
        assert_eq!(options.modes, vec![ModeId(1), ModeId(3), ModeId(4)]);
        assert!(options.choose_modes(vec![ModeId(2)]).is_none());
        let mut local = 500;
        choose_mode(&mut copy, &mut local, 4);
        resolve(&mut copy, &mut local);
        player_answer(&mut copy, &mut local, oracle, power, at_exile);
    }
    let old = object_in(&game, None, ZoneKind::Battlefield, oracle);
    choose_mode(&mut game, &mut id, 4);
    resolve(&mut game, &mut id);
    assert_ne!(old, object_in(&game, None, ZoneKind::Exile, oracle));
    let mut acting = root(&game, A).unwrap();
    player_answer(&mut acting, &mut 600, oracle, power, at_exile);
    // A scalar decision belongs to its chooser. A waiting viewer has no
    // private continuation from which to make an independent choice.
    match root(&game, B) {
        Ok(other) => assert!(
            other
                .pending_value_decision()
                .is_none_or(|q| q.authority == A)
        ),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("waiting opponent: {error:?}"),
    }
    player_answer(&mut game, &mut id, oracle, power, at_exile);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        permanent(&copy, oracle, B, power);
        let mut local = 700;
        next_mode(&mut copy, &mut local, B, phase);
        let question = copy.pending_mode_decision().unwrap();
        assert_eq!(
            question.modes,
            vec![ModeId(1), ModeId(2), ModeId(3), ModeId(4)]
        );
        choose_mode(&mut copy, &mut local, 2);
        resolve(&mut copy, &mut local);
        assert_eq!([life(&copy, A), life(&copy, B)], final_life);
    }
}

fn draw(source: &str, oracle: &str, phase: PhaseKind, expected: i64) {
    let (mut game, mut id) = fixture(source, oracle);
    next_mode(&mut game, &mut id, A, phase);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let held = region(&copy, A, ZoneKind::Hand).len();
        let mut local = 800;
        choose_mode(&mut copy, &mut local, 1);
        resolve(&mut copy, &mut local);
        assert_eq!(region(&copy, A, ZoneKind::Hand).len(), held + 1);
        assert_eq!(life(&copy, A), expected);
        assert_eq!(life(&copy, B), 20);
    }
}
