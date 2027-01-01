//! A spell keeps its place in this turn's cast order through later responses.
use crate::common::{advance_quietly, issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{HistoryFactKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SemanticObjectReference, SemanticReferenceGraph, SemanticReferenceTarget, SimulationError,
    Target, TargetSelection,
};
use vizier_rules::HistoryZone;

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const GUESS: &str = "b036eac6-60db-48ca-b6e1-b42afac959bd";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

fn committed(result: &MagicOutcome) {
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("second_guess.jsonl"));
    let mut rows = vec![
        (GUESS, A, ZoneKind::Hand),
        (MEMNITE, A, ZoneKind::Hand),
        (BOLT, A, ZoneKind::Hand),
        (SHOCK, B, ZoneKind::Hand),
        (ORNITHOPTER, B, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MOUNTAIN, B, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((MEMNITE, player, ZoneKind::Library), 4));
    }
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
        MatchId([137; 16]),
        [137; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    main_phase(&mut game, &mut id, A);
    (game, id)
}

fn main_phase(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    for _ in 0..64 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == player
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
        committed(&advance_quietly(game, id));
    }
    panic!("did not reach main phase");
}

fn begin(game: &mut MagicEngine, id: &mut u64, player: PlayerId, oracle: &str) -> MagicOutcome {
    let object = object_in(game, Some(player), ZoneKind::Hand, oracle);
    issued(game, id, player, &MagicCommand::CastSpell { object })
}

fn pay(game: &mut MagicEngine, id: &mut u64) {
    let payment = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    committed(&issued_payment(game, &payment, command));
    *id = command.0 + 1;
}

fn first_cast(game: &mut MagicEngine, id: &mut u64) {
    let outcome = begin(game, id, A, MEMNITE);
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        pay(game, id);
    } else {
        committed(&outcome);
    }
    resolve(game, id);
    object_in(game, None, ZoneKind::Battlefield, MEMNITE);
}

fn damage(game: &mut MagicEngine, id: &mut u64, caster: PlayerId, oracle: &str, to: PlayerId) {
    let MagicOutcome::Suspended(choice) = begin(game, id, caster, oracle) else {
        panic!("damage target");
    };
    let command = choice.choose_single(Target::Player(to)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let result = issued(game, id, caster, &command);
    assert!(matches!(result, MagicOutcome::SuspendedPayment(_)));
    pay(game, id);
}

// Departed and unnamed objects still occupy a place. Each live spell must
// use the recipient's own handle for that stack incarnation.
fn casts(graph: &SemanticReferenceGraph) -> Vec<Option<SemanticObjectReference>> {
    graph
        .rules_history
        .iter()
        .filter_map(|fact| {
            if let HistoryFactKind::Moved { object, change } = &fact.kind
                && !change.departed
                && change.to == Some(HistoryZone::Stack)
            {
                return Some(*object);
            }
            None
        })
        .collect()
}

fn choose_second(game: &mut MagicEngine, id: &mut u64) {
    let second = object_in(game, None, ZoneKind::Stack, SHOCK);
    let third = object_in(game, None, ZoneKind::Stack, BOLT);
    let choice = game.pending_target_decision().unwrap();
    assert_eq!(choice.authority, A);
    assert_eq!(choice.groups.len(), 1);
    assert_eq!(choice.groups[0].legal_targets, [Target::Object(second)]);
    assert!(choice.choose_single(Target::Object(third)).is_none());
    let forged = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups: vec![TargetSelection {
            group_id: choice.groups[0].id,
            targets: vec![Target::Object(third)],
            divisions: vec![],
        }],
    };
    *id = game.pending_command_id().unwrap().0;
    let mut rejected = game.clone();
    let before = rejected.state().clone();
    assert!(matches!(
        submit(&mut rejected, id, A, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(rejected.state(), &before);
    let command = choice.choose_single(Target::Object(second)).unwrap();
    let outcome = issued(game, id, A, &command);
    assert!(matches!(outcome, MagicOutcome::SuspendedPayment(_)));
}

fn finish(game: &mut MagicEngine, id: &mut u64) {
    resolve(game, id);
    object_in(game, Some(B), ZoneKind::Graveyard, SHOCK);
    object_in(game, Some(A), ZoneKind::Graveyard, GUESS);
    object_in(game, None, ZoneKind::Stack, BOLT);
    resolve(game, id);
    object_in(game, Some(A), ZoneKind::Graveyard, BOLT);
    let graph = game.semantic_reference_graph(A).unwrap();
    assert!(graph.stack.is_empty());
    let life = |id| {
        graph
            .players
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .life
            .get()
    };
    assert_eq!((life(A), life(B)), (20, 17));
}

#[test]
fn cast_position_survives_round_trip_choice_payment_and_resolution() {
    let (mut game, mut id) = fixture();
    for viewer in [A, B] {
        root_with_graph(&game, viewer, |graph| {
            assert!(graph.visible_other_hands.is_empty());
            assert!(casts(graph).is_empty());
        })
        .unwrap();
    }
    first_cast(&mut game, &mut id);
    for viewer in [A, B] {
        root_with_graph(&game, viewer, |graph| {
            assert!(graph.stack.is_empty());
            assert_eq!(casts(graph).len(), 1);
        })
        .unwrap();
    }
    committed(&pass(&mut game, &mut id));
    damage(&mut game, &mut id, B, SHOCK, A);
    committed(&pass(&mut game, &mut id));
    damage(&mut game, &mut id, A, BOLT, B);

    for viewer in [A, B] {
        let mut rebuilt =
            root_with_graph(&game, viewer, |graph| {
                let records = casts(graph);
                assert_eq!(records.len(), 3);
                assert!(graph.visible_other_hands.is_empty());
                for record in &records[1..] {
                    assert!(graph.stack.iter().any(|row| {
                        *record == Some(SemanticObjectReference::Present(row.object))
                    }));
                }
                assert_ne!(records[1], records[2]);
            })
            .unwrap();
        let mut next = 100;
        assert!(matches!(
            begin(&mut rebuilt, &mut next, A, GUESS),
            MagicOutcome::Suspended(_)
        ));
        choose_second(&mut rebuilt, &mut next);
        pay(&mut rebuilt, &mut next);
        finish(&mut rebuilt, &mut next);
    }
    assert!(matches!(
        begin(&mut game, &mut id, A, GUESS),
        MagicOutcome::Suspended(_)
    ));
    let mut chooser = root_with_graph(&game, A, |graph| {
        let expected = SemanticReferenceTarget::Object(casts(graph)[1].unwrap());
        let targets = graph.pending_targets.as_ref().unwrap();
        assert_eq!(targets.groups[0].legal_targets, [expected]);
    })
    .unwrap();
    let mut next = chooser.pending_command_id().unwrap().0;
    choose_second(&mut chooser, &mut next);
    pay(&mut chooser, &mut next);
    finish(&mut chooser, &mut next);
    let forged = root_with_graph(&game, A, |graph| {
        let third = SemanticReferenceTarget::Object(casts(graph)[2].unwrap());
        graph.pending_targets.as_mut().unwrap().groups[0].legal_targets[0] = third;
    });
    assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    observer(&game);
    let before_choice = game.semantic_reference_graph(B).unwrap();

    choose_second(&mut game, &mut id);
    let mut payer = root_with_graph(&game, A, |graph| {
        let expected = SemanticReferenceTarget::Object(casts(graph)[1].unwrap());
        let payment = graph.pending_payment.as_ref().unwrap();
        assert_eq!(payment.announcement.target_groups, [vec![expected]]);
    })
    .unwrap();
    observer(&game);
    assert_eq!(before_choice, game.semantic_reference_graph(B).unwrap());
    pay(&mut payer, &mut next);
    finish(&mut payer, &mut next);
    pay(&mut game, &mut id);
    for viewer in [A, B] {
        let mut rebuilt = root(&game, viewer).unwrap();
        finish(&mut rebuilt, &mut 200);
    }
    finish(&mut game, &mut id);
    for viewer in [A, B] {
        root_with_graph(&game, viewer, |graph| {
            assert_eq!(casts(graph).len(), 4);
            assert!(graph.visible_other_hands.is_empty());
        })
        .unwrap();
    }
}

fn observer(game: &MagicEngine) {
    let result = root_with_graph(game, B, |graph| {
        assert!(graph.visible_other_hands.is_empty());
        assert!(graph.pending_targets.is_none());
        assert!(graph.pending_payment.is_none());
    });
    assert!(matches!(
        result,
        Ok(_) | Err(SimulationError::IncompleteKnowledge)
    ));
}

#[test]
fn a_new_turn_starts_the_cast_sequence_again() {
    let (mut game, mut id) = fixture();
    first_cast(&mut game, &mut id);
    main_phase(&mut game, &mut id, B);
    damage(&mut game, &mut id, B, SHOCK, A);
    committed(&pass(&mut game, &mut id));
    for viewer in [A, B] {
        let mut rebuilt = root_with_graph(&game, viewer, |graph| {
            assert_eq!(casts(graph).len(), 1);
        })
        .unwrap();
        let object = object_in(&rebuilt, Some(A), ZoneKind::Hand, GUESS);
        let before = rebuilt.state().clone();
        assert!(matches!(
            submit(
                &mut rebuilt,
                &mut 100,
                A,
                MagicCommand::CastSpell { object }
            ),
            MagicOutcome::Rejected(CommandRejection::NoLegalTargets)
        ));
        assert_eq!(rebuilt.state(), &before);
    }
}
