//! Spin into Myth moves the target first. Only the caster sees the chosen window.
use crate::common::{issued, issued_payment, pass, region, wire_pack};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_core::{CardDefId, MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPIN: &str = "4a4cf6e2-8673-45b8-bc21-cd030f312cd1";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn fixture(owner: PlayerId, opponent: &[&str]) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("spin_into_myth.jsonl"));
    let mut rows = vec![
        (SPIN, A, ZoneKind::Hand),
        (BEAR, owner, ZoneKind::Battlefield),
    ];
    rows.extend([(ISLAND, A, ZoneKind::Battlefield); 5]);
    rows.extend([(ISLAND, A, ZoneKind::Library); 4]);
    rows.extend(opponent.iter().map(|&card| (card, B, ZoneKind::Library)));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([86; 16]),
        [86; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, ISLAND, 5);
    (game, id)
}

fn library(game: &MagicEngine, owner: PlayerId) -> Vec<CardDefId> {
    let flow = game.state().active_flow_context().unwrap();
    region(game, owner, ZoneKind::Library)
        .into_iter()
        .rev()
        .map(|card| {
            flow.objects()
                .find(|(id, _)| *id == card)
                .unwrap()
                .1
                .representation
                .card_like()
                .unwrap()
                .card_definition()
                .unwrap()
        })
        .collect()
}

fn cast(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, SPIN);
    let target = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let MagicOutcome::Suspended(choice) = issued(game, id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("expected a creature target");
    };
    let land = object_in(game, None, ZoneKind::Battlefield, ISLAND);
    assert!(choice.choose_single(Target::Object(land)).is_none());
    let command = choice.choose_single(Target::Object(target)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let result = issued(game, id, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = result {
        let command = game.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment(game, &payment, command),
            MagicOutcome::Committed(_)
        ));
        *id = command.0 + 1;
    } else {
        assert!(matches!(result, MagicOutcome::Committed(_)));
    }
}

fn choose_opponent(game: &mut MagicEngine, mut id: u64, owner: PlayerId) -> MagicOutcome {
    assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    let outcome = pass(game, &mut id);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "opponent: {outcome:?}"
    );
    let bear = game.card_pack().id_for_oracle(BEAR).unwrap();
    assert_eq!(library(game, owner).first(), Some(&bear));
    assert!(matches!(
        root_with_graph(game, B, |graph| {
            assert!(graph.is_private_wait_for(B));
        }),
        Err(SimulationError::IncompleteKnowledge)
    ));
    *game = root(game, A).unwrap();
    let decision = game.pending_value_decision().unwrap();
    assert_eq!((decision.player, decision.authority), (A, A));
    assert_eq!(decision.candidates, vec![DecisionValue::Player(B)]);
    let command = MagicCommand::ChooseValue {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        value: DecisionValue::Player(B),
    };
    id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, A, &command)
}

fn private_window(game: &MagicEngine, expected: &[CardDefId]) -> MagicEngine {
    let bear = game.card_pack().id_for_oracle(BEAR).unwrap();
    assert!(matches!(
        root_with_graph(game, B, |graph| {
            assert!(graph.is_private_wait_for(B));
            assert!(graph.pending_object_group.is_none());
            // The public move may identify the departed creature. No other
            // identity is shared by the caster's private look.
            assert!(
                graph
                    .visible_library
                    .iter()
                    .all(|row| row.definition == bear)
            );
        }),
        Err(SimulationError::IncompleteKnowledge)
    ));
    // Replaying a changed answer must not turn the opponent's inspection
    // into a scry of the caster's library.
    assert!(
        root_with_graph(game, A, |graph| {
            let progress = graph.resolution_progress.as_mut().unwrap();
            assert_eq!(progress.answers, vec![DecisionValue::Player(B)]);
            progress.answers[0] = DecisionValue::Player(A);
        })
        .is_err()
    );
    let copy = root_with_graph(game, A, |graph| {
        let choice = graph.pending_object_group.as_ref().unwrap();
        assert_eq!(choice.decision_player, A);
        assert!(choice.ordered);
        assert_eq!(choice.candidates.len(), expected.len());
        for (depth, (handle, definition)) in choice.candidates.iter().zip(expected).enumerate() {
            let row = graph
                .visible_library
                .iter()
                .find(|row| row.handle == *handle)
                .unwrap();
            assert_eq!(
                (row.owner, row.depth, row.definition),
                (B, u32::try_from(depth).unwrap(), *definition)
            );
        }
        assert_eq!(
            graph
                .visible_library
                .iter()
                .filter(|row| row.owner == B)
                .count(),
            expected.len()
        );
    })
    .unwrap();
    let choice = copy.pending_object_group_decision().unwrap();
    assert_eq!((choice.player, choice.authority), (A, A));
    assert_eq!(choice.maximum as usize, expected.len());
    assert!(choice.ordered);
    let library = region(&copy, B, ZoneKind::Library);
    assert_eq!(
        choice.candidates,
        library
            .into_iter()
            .rev()
            .take(expected.len())
            .collect::<Vec<_>>()
    );
    let first = choice.candidates[0];
    assert!(choice.choose(vec![first, first]).is_none());
    let own = region(&copy, A, ZoneKind::Library)[0];
    assert!(choice.choose(vec![own]).is_none());
    copy
}

fn answer(game: &mut MagicEngine, indices: &[usize]) -> MagicOutcome {
    let choice = game.pending_object_group_decision().unwrap();
    let cards = indices.iter().map(|i| choice.candidates[*i]).collect();
    let command = choice.choose(cards).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, A, &command)
}

fn finished(game: &MagicEngine, a: &[CardDefId], b: &[CardDefId]) {
    for viewer in [A, B] {
        let restored = root(game, viewer).unwrap();
        assert_eq!(library(&restored, A), a);
        assert_eq!(library(&restored, B), b);
        object_in(&restored, Some(A), ZoneKind::Graveyard, SPIN);
        assert!(restored.pending_object_group_decision().is_none());
    }
}

#[test]
fn both_recipients_resume_before_the_move_and_after_the_private_order() {
    let (mut game, mut id) = fixture(B, &[PLAINS, SWAMP]);
    let before = library(&game, B);
    let own = library(&game, A);
    let bear = game.card_pack().id_for_oracle(BEAR).unwrap();
    cast(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        assert!(matches!(
            choose_opponent(&mut copy, id, B),
            MagicOutcome::SuspendedObjectGroup(_)
        ));
        let expected = [bear, before[0]];
        let mut order = private_window(&copy, &expected);
        assert_eq!(order.pending_object_group_decision().unwrap().minimum, 0);
        assert!(matches!(
            answer(&mut order, &[]),
            MagicOutcome::SuspendedObjectGroup(_)
        ));
        let mut top = private_window(&order, &expected);
        let choice = top.pending_object_group_decision().unwrap();
        assert_eq!(choice.minimum, 2);
        assert!(choice.choose(vec![choice.candidates[0]]).is_none());
        assert!(matches!(
            answer(&mut top, &[1, 0]),
            MagicOutcome::Committed(_)
        ));
        finished(&top, &own, &[before[0], bear, before[1]]);

        let mut bottom = private_window(&copy, &expected);
        assert!(matches!(
            answer(&mut bottom, &[0, 1]),
            MagicOutcome::Committed(_)
        ));
        finished(&bottom, &own, &[before[1], before[0], bear]);
    }
}

#[test]
fn own_creature_moves_home_while_the_opponent_supplies_zero_one_or_two_cards() {
    for size in 0..=2 {
        let (mut game, mut id) = fixture(A, &[PLAINS, SWAMP][..size]);
        let mut own = library(&game, A);
        own.insert(0, game.card_pack().id_for_oracle(BEAR).unwrap());
        let mut theirs = library(&game, B);
        cast(&mut game, &mut id);
        let result = choose_opponent(&mut game, id, A);
        if size == 0 {
            assert!(matches!(result, MagicOutcome::Committed(_)));
        } else {
            assert!(matches!(result, MagicOutcome::SuspendedObjectGroup(_)));
            game = private_window(&game, &theirs);
            assert!(matches!(
                answer(&mut game, &[0]),
                MagicOutcome::Committed(_)
            ));
            theirs.rotate_left(1);
        }
        finished(&game, &own, &theirs);
    }
}
