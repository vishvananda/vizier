use crate::guess::{
    A, B, BEARS, FOREST, answer, assert_private, deciding, puzzle, respond, settled,
};
use crate::{common, knight};
use vizier_magic_wire::state::{DecisionValue, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, SimulationError};

const SOURCE: &str = include_str!("master_of_predicaments.jsonl");
const MASTER: &str = "503447d9-2489-46d7-b5aa-a14bbb22dcc8";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

fn damage() -> MagicEngine {
    let mut game = puzzle(
        SOURCE,
        &[
            (MASTER, ZoneKind::Battlefield),
            (MASTER, ZoneKind::Hand),
            (CRAB, ZoneKind::Hand),
            (BEARS, ZoneKind::Hand),
            (FOREST, ZoneKind::Hand),
        ],
    );
    let source = knight::object_in(&game, None, ZoneKind::Battlefield, MASTER);
    let mut id = 1;
    for _ in 0..32 {
        if let Some(group) = game.pending_object_group_decision() {
            assert_eq!((group.player, group.minimum, group.maximum), (A, 1, 1));
            assert_eq!(group.candidates.len(), 4);
            let view = game.project(B);
            assert_eq!(view.players.iter().find(|p| p.id == B).unwrap().life, 16);
            assert!(view.object_group.is_none());
            return game;
        }
        let view = game.project(A);
        let outcome = if view.priority.holder.is_some() {
            common::pass(&mut game, &mut id)
        } else if view.turn.step == Some(StepKind::DeclareAttackers) {
            common::issued(
                &mut game,
                &mut id,
                A,
                &MagicCommand::DeclareAttackers {
                    attackers: vec![source],
                    attacker_defenders: Vec::new(),
                    defender: B,
                    bands: Vec::new(),
                },
            )
        } else {
            assert_eq!(view.turn.step, Some(StepKind::DeclareBlockers));
            common::issued(
                &mut game,
                &mut id,
                B,
                &MagicCommand::DeclareBlockers { blocks: Vec::new() },
            )
        };
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("missing combat damage trigger");
}

fn select(game: &mut MagicEngine, oracle: &str) {
    let card = knight::object_in(game, Some(A), ZoneKind::Hand, oracle);
    let group = game.pending_object_group_decision().unwrap();
    assert!(group.choose(vec![]).is_none());
    let command = group.choose(vec![card]).unwrap();
    let outcome = respond(game, A, &command);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "{outcome:?}"
    );
    assert_private(game, 4);
    let choice = game.project(B).value_choice.unwrap();
    assert_eq!(
        choice.labels,
        ["Mana value is at most 4", "Mana value is greater than 4"]
    );
    assert_eq!(
        choice.candidates,
        [DecisionValue::Bool(false), DecisionValue::Bool(true)]
    );
    assert!(game.project(A).value_choice.is_none());
}

fn cast(game: &mut MagicEngine, oracle: &str) {
    let selected = knight::object_in(game, Some(A), ZoneKind::Hand, oracle);
    let other = knight::object_in(game, Some(A), ZoneKind::Hand, BEARS);
    let offer = game.pending_object_choice_decision().unwrap();
    assert_eq!(offer.candidates, [selected]);
    assert!(offer.choose(other).is_none());
    let command = offer.choose(selected).unwrap();
    let outcome = respond(game, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let id = game.pending_command_id().unwrap();
        assert!(matches!(
            common::issued_payment(game, &payment, id),
            MagicOutcome::Committed(_)
        ));
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert_eq!(game.project(A).turn.step, Some(StepKind::CombatDamage));
    assert_eq!(game.project(B).stack.len(), 1);
    assert_private(game, 3);
    settled(game);
    let mut id = 10_000;
    knight::resolve(game, &mut id);
    assert_eq!(game.project(A).battlefield.len(), 2);
    knight::object_in(game, None, ZoneKind::Battlefield, oracle);
    knight::object_in(game, Some(A), ZoneKind::Hand, BEARS);
    settled(game);
}

#[test]
fn private_card_wrong_answer_and_immediate_free_cast() {
    let waiting = damage();
    let mut prior = None;
    for (oracle, above) in [(CRAB, false), (MASTER, true)] {
        let mut game = waiting.clone();
        let mut copy = deciding(&game, A);
        select(&mut game, oracle);
        select(&mut copy, oracle);
        let question = game.project(B).value_choice.unwrap();
        if let Some(first) = prior {
            assert_eq!(question, first);
        }
        prior = Some(question);
        assert!(matches!(
            knight::root_with_graph(&game, B, |graph| {
                let record = graph.resolution_progress.as_mut().unwrap();
                assert_eq!(record.selections, [vec![None]]);
                record.selections.clear();
            }),
            Err(SimulationError::InvalidObservation)
        ));
        let mut correct = deciding(&game, B);
        answer(&mut correct, B, DecisionValue::Bool(above));
        assert!(correct.pending_object_choice_decision().is_none());
        assert_private(&correct, 4);
        settled(&correct);
        let mut guessed = deciding(&game, B);
        answer(&mut guessed, B, DecisionValue::Bool(!above));
        answer(&mut game, B, DecisionValue::Bool(!above));
        assert!(game.project(B).object_choice.is_none());
        assert_private(&game, 4);
        assert!(matches!(
            knight::root_with_graph(&game, A, |graph| {
                let record = graph.resolution_progress.as_mut().unwrap();
                assert_eq!(record.answers, [DecisionValue::Bool(!above)]);
                record.answers[0] = DecisionValue::Bool(above);
            }),
            Err(SimulationError::InvalidObservation)
        ));
        let mut decline = deciding(&game, A);
        let cancel = decline.pending_object_choice_decision().unwrap().cancel();
        assert!(matches!(
            respond(&mut decline, A, &cancel),
            MagicOutcome::Committed(_)
        ));
        assert_private(&decline, 4);
        settled(&decline);
        let mut offer = deciding(&game, A);
        cast(&mut offer, oracle);
        cast(&mut game, oracle);
    }
}

#[test]
fn a_land_is_never_a_spell_candidate() {
    let mut game = damage();
    select(&mut game, FOREST);
    answer(&mut game, B, DecisionValue::Bool(true));
    let mut root = deciding(&game, A);
    let offer = root.pending_object_choice_decision().unwrap();
    assert!(offer.candidates.is_empty());
    assert!(matches!(
        respond(&mut root, A, &offer.cancel()),
        MagicOutcome::Committed(_)
    ));
    assert_private(&root, 4);
    settled(&root);
}
