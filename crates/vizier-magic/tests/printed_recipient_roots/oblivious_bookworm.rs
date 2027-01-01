//! A public event count survives departure without disclosing the hidden card.
#![forbid(clippy::wildcard_enum_match_arm)]

#[path = "oblivious_bookworm/cast_origin.rs"]
mod cast_origin;

use crate::common::{advance_quietly, issued, issued_payment, region, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    DecisionValue, HistoryFactKind, PerformedKeywordAction, PhaseKind, PlayerTally, StepKind,
    ZoneKind,
};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SemanticReferenceGraph, SemanticRowRepresentation, SimulationError,
};

const SOURCE: &str = include_str!("oblivious_bookworm.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BOOKWORM: &str = "300fd0a2-23e6-4da9-bfaa-ad626097d5b5";
const SUMMONS: &str = "0f5b79ca-9f80-420b-a6c5-bb2a9a95c7e7";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn advance(game: &mut MagicEngine, id: &mut u64, phase: PhaseKind, actor: PlayerId) {
    for _ in 0..64 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == phase && turn.normal_turn_player == actor {
            return;
        }
        let result = advance_quietly(game, id);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    panic!("expected phase {phase:?} of {actor:?}");
}

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (BOOKWORM, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (SUMMONS, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Hand),
    ];
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((MEMNITE, owner, ZoneKind::Library), 6));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([131; 16]),
        [131; 32],
        pack,
        &PuzzleSetup {
            cards,
            life: [20, 20],
        },
    )
    .unwrap();
    let mut id = 1;
    advance(&mut game, &mut id, PhaseKind::PrecombatMain, A);
    (game, id)
}

fn manifest(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, SUMMONS);
    let result = issued(game, id, A, &MagicCommand::CastSpell { object });
    assert!(matches!(result, MagicOutcome::SuspendedPayment(_)));
    let command = game.pending_command_id().unwrap();
    let pending = game.pending_payment().unwrap();
    let paid = issued_payment(game, &pending, command);
    assert!(matches!(paid, MagicOutcome::Committed(_)));
    *id = command.0 + 1;
    resolve(game, id);
}

fn at_end(game: &mut MagicEngine, id: &mut u64) {
    advance(game, id, PhaseKind::Ending, A);
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(flow.flow().turn.step, Some(StepKind::End));
    for _ in 0..2 {
        let outcome = advance_quietly(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "{outcome:?}"
        );
    }
    let choice = game.pending_value_decision().unwrap();
    assert_eq!(choice.authority, A);
    assert_eq!(choice.candidates.len(), 2);
    assert!(choice.candidates.contains(&DecisionValue::Bool(false)));
    assert!(choice.candidates.contains(&DecisionValue::Bool(true)));
}

fn answer(game: &mut MagicEngine, accept: bool) -> MagicOutcome {
    let choice = game.pending_value_decision().unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    issued(
        game,
        &mut id,
        A,
        &MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(accept),
        },
    )
}

fn counts(graph: &SemanticReferenceGraph, expected: [usize; 2]) {
    for (tally, wanted) in [
        (PlayerTally::FaceDownEntry, expected[0]),
        (PlayerTally::TurnedPermanentFaceUp, expected[1]),
    ] {
        let mut count = 0;
        for fact in &graph.rules_history {
            if let HistoryFactKind::Tallied {
                player,
                tally: recorded,
                amount,
            } = &fact.kind
                && *recorded == tally
            {
                assert_eq!(*player, A);
                assert_eq!(amount.get(), 1);
                count += 1;
            }
        }
        assert_eq!(count, wanted);
    }
}

fn hand(game: &MagicEngine) -> usize {
    region(game, A, ZoneKind::Hand).len()
}

fn keep_draw(game: &MagicEngine) {
    let before = hand(game);
    let mut choosing = root(game, A).unwrap();
    let outcome = answer(&mut choosing, true);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(choosing.open_decision().is_none());
    assert_eq!(hand(&choosing), before + 1);
    for viewer in [A, B] {
        assert_eq!(hand(&root(&choosing, viewer).unwrap()), before + 1);
    }
}

#[test]
fn entry_is_public_while_the_manifested_identity_is_private() {
    let (mut game, mut id) = fixture();
    for viewer in [A, B] {
        root_with_graph(&game, viewer, |graph| counts(graph, [0, 0])).unwrap();
    }
    manifest(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root_with_graph(&game, viewer, |graph| {
            counts(graph, [1, 0]);
            let row = graph
                .battlefield
                .iter()
                .find(|row| row.representation.is_face_down())
                .unwrap();
            match &row.representation {
                SemanticRowRepresentation::Known(card) => {
                    assert_eq!(viewer, A);
                    assert_eq!(
                        card.card_definition(),
                        game.card_pack().id_for_oracle(MEMNITE)
                    );
                }
                SemanticRowRepresentation::OpaqueFaceDown(_) => assert_eq!(viewer, B),
            }
        })
        .unwrap();
        at_end(&mut copy, &mut 100);
        keep_draw(&copy);
    }
    let bad = root_with_graph(&game, B, |graph| {
        for fact in &mut graph.rules_history {
            if let HistoryFactKind::Tallied {
                tally: PlayerTally::FaceDownEntry,
                amount,
                ..
            } = &mut fact.kind
            {
                *amount = 2_i64.into();
            }
        }
    });
    assert!(matches!(bad, Err(SimulationError::InvalidObservation)));
}

#[test]
fn a_later_turn_requires_a_new_act_even_with_the_same_permanent() {
    let (mut game, mut id) = fixture();
    manifest(&mut game, &mut id);
    at_end(&mut game, &mut id);
    let before = hand(&game);
    assert!(matches!(
        answer(&mut game, false),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(hand(&game), before);
    assert!(game.open_decision().is_none());
    id += 1;
    advance(&mut game, &mut id, PhaseKind::PrecombatMain, B);
    advance(&mut game, &mut id, PhaseKind::PrecombatMain, A);
    for viewer in [A, B] {
        let mut copy = root_with_graph(&game, viewer, |graph| counts(graph, [0, 0])).unwrap();
        let source = object_in(&copy, None, ZoneKind::Battlefield, MEMNITE);
        let command = MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        };
        let mut next = 100;
        let outcome = issued(&mut copy, &mut next, A, &command);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let mut after = root_with_graph(&copy, viewer, |graph| counts(graph, [0, 1])).unwrap();
        at_end(&mut after, &mut 200);
        keep_draw(&after);
    }
    at_end(&mut game, &mut id);
    discard_one(&game);
}

fn discard_one(game: &MagicEngine) {
    let before = hand(game);
    let mut actor = root(game, A).unwrap();
    let outcome = answer(&mut actor, true);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
        ),
        "{outcome:?}"
    );
    assert_eq!(hand(&actor), before + 1);
    let observer = root_with_graph(&actor, B, |graph| {
        assert!(graph.is_private_wait_for(B));
        assert!(graph.pending_object_choice.is_none());
        assert_eq!(graph.decision_control.unwrap().authority, A);
    });
    assert!(matches!(
        observer,
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut choice = root(&actor, A).unwrap();
    let decision = choice.pending_object_choice_decision().unwrap();
    assert_eq!(decision.authority, A);
    assert_eq!(decision.candidates.len(), before + 1);
    let card = object_in(&choice, Some(A), ZoneKind::Hand, BEAR);
    let wrong = object_in(&choice, None, ZoneKind::Battlefield, BOOKWORM);
    assert!(decision.choose(wrong).is_none());
    let mut id = choice.pending_command_id().unwrap().0;
    let result = issued(&mut choice, &mut id, A, &decision.choose(card).unwrap());
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    assert!(choice.open_decision().is_none());
    for viewer in [A, B] {
        let settled = root(&choice, viewer).unwrap();
        assert_eq!(hand(&settled), before);
        object_in(&settled, Some(A), ZoneKind::Graveyard, BEAR);
    }
}

#[test]
fn each_recipient_continues_to_the_controllers_mandatory_discard() {
    let (game, _) = fixture();
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        at_end(&mut copy, &mut 100);
        discard_one(&copy);
    }
}

#[test]
fn face_history_tags_round_trip_and_unknown_numbers_stay_unknown() {
    for tally in [
        PlayerTally::FaceDownEntry,
        PlayerTally::TurnedPermanentFaceUp,
    ] {
        assert!(!tally.is_game_total());
        assert_eq!(PlayerTally::from_tag(u32::from(tally.tag())), Some(tally));
    }
    let act = PerformedKeywordAction::TurnPermanentFaceUp;
    assert_eq!(
        PerformedKeywordAction::from_tag(u32::from(act.tag())),
        Some(act)
    );
    assert_eq!(PlayerTally::from_tag(u32::MAX), None);
    assert_eq!(PerformedKeywordAction::from_tag(u32::MAX), None);
}
