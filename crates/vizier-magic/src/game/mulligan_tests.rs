use super::*;
use crate::VisibleActionKind;
use crate::game::{mulligan, mulligan_choice};
use crate::state::{OpeningHandStatus, PhaseKind};

#[path = "mulligan_departure_tests.rs"]
mod departure;

fn setup(count: u32, size: usize) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let mountain = pack.id_for_oracle(MOUNTAIN).unwrap();
    let mut topology =
        TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20.into());
    topology.players = (1..=count)
        .map(|id| PlayerTopology {
            seat: SeatId(id - 1),
            player: PlayerId(id),
            starting_life: 20.into(),
        })
        .collect();
    topology.active_player = PlayerId(2);
    MagicEngine::new_complete_with_topology(
        MatchId([71; 16]),
        [72; 32],
        pack,
        &topology,
        (1..=count)
            .map(|id| (PlayerId(id), vec![mountain; 12]))
            .collect(),
        size,
    )
    .unwrap()
}

fn declare(engine: &mut MagicEngine, player: PlayerId, take: bool) {
    let command = if take {
        MagicCommand::Mulligan
    } else {
        MagicCommand::KeepOpeningHand
    };
    let id = engine.state.revision.0 + 100;
    let outcome = engine.submit(meta(engine, player, id), command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn cards(engine: &MagicEngine, player: PlayerId, zone: ZoneKind) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(zone, Some(player)))
        .to_vec()
}

fn restore(engine: &MagicEngine) -> MagicEngine {
    let result =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    assert_eq!(result.serialization_record(), engine.serialization_record());
    result
}

fn bottom(engine: &mut MagicEngine, reverse: bool) -> (MagicCommandMeta, MagicCommand) {
    let decision = engine
        .pending_object_group_decision()
        .expect("bottom choice");
    let cursor = engine.in_flight.as_ref().unwrap();
    let mut command_meta = meta(engine, decision.player, cursor.meta.command_id.0);
    command_meta.base_revision = cursor.meta.base_revision;
    let mut objects = decision
        .candidates
        .iter()
        .take(usize::try_from(decision.minimum).unwrap())
        .copied()
        .collect::<Vec<_>>();
    if reverse {
        objects.reverse();
    }
    let command = MagicCommand::ChooseObjectGroup {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        objects,
    };
    let outcome = engine.submit(command_meta, command.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    (command_meta, command)
}

#[test]
fn mulligans_collect_ordered_declarations_before_simultaneous_redraw() {
    crate::game::opening_battlefield_tests::placement_waits_for_keeps_is_optional_and_resumes_after_checkpoint();
    crate::game::opening_battlefield_tests::multiple_selected_cards_move_and_invalid_or_stale_choices_preserve_pending();
    let mut engine = setup(2, 3);
    let first = PlayerId(2);
    let second = PlayerId(1);
    let hands = [
        cards(&engine, first, ZoneKind::Hand),
        cards(&engine, second, ZoneKind::Hand),
    ];
    assert_eq!(mulligan::next_player(&engine), Some(first));
    assert!(
        engine
            .project(second)
            .actions
            .iter()
            .all(|offer| offer.kind == crate::VisibleActionKind::Concede)
    );
    assert!(
        engine
            .project(first)
            .actions
            .iter()
            .any(|offer| offer.kind == VisibleActionKind::Mulligan)
    );
    let rejected = engine.submit(meta(&engine, second, 1), MagicCommand::Mulligan);
    assert!(matches!(
        rejected,
        MagicOutcome::Rejected(CommandRejection::OpeningHandClosed)
    ));
    let before_rng = engine.state.rng;
    declare(&mut engine, first, true);
    assert_eq!(cards(&engine, first, ZoneKind::Hand), hands[0]);
    assert_eq!(cards(&engine, second, ZoneKind::Hand), hands[1]);
    assert_eq!(engine.state.rng, before_rng);
    engine = restore(&engine);
    declare(&mut engine, second, true);
    let batch = engine.batches.last().unwrap();
    let moves = batch
        .events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(batch.transitions.len()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        moves,
        vec![6, 6],
        "both hands return and redraw in joint batches"
    );
    assert_ne!(engine.state.rng, before_rng);
    assert_eq!(mulligan::next_player(&engine), None);
    assert_eq!(mulligan_choice::current_choice(&engine).unwrap().0, first);
    let other = engine.project(second);
    assert!(other.object_group.is_none());
    engine = restore(&engine);
    let (answer_meta, answer) = bottom(&mut engine, false);
    assert_eq!(mulligan_choice::current_choice(&engine).unwrap().0, second);
    let saved = engine.serialization_record();
    assert_eq!(
        engine.submit(answer_meta, answer),
        MagicOutcome::Committed(saved.batches.last().unwrap().clone())
    );
    assert_eq!(engine.serialization_record(), saved);
    engine = restore(&engine);
    bottom(&mut engine, false);
    assert_eq!(mulligan::next_player(&engine), Some(first));
    for player in [first, second] {
        assert_eq!(cards(&engine, player, ZoneKind::Hand).len(), 2);
        assert_eq!(
            engine.player(player).unwrap().opening_hand.mulligans_taken,
            1
        );
        declare(&mut engine, player, false);
    }
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn mulligans_repeat_to_zero_and_preserve_kept_players() {
    let mut engine = setup(2, 3);
    let player = PlayerId(2);
    let other = PlayerId(1);
    let kept_hand = cards(&engine, other, ZoneKind::Hand);
    declare(&mut engine, player, true);
    declare(&mut engine, other, false);
    for number in 1..=3 {
        if number > 1 {
            declare(&mut engine, player, true);
        }
        let decision = engine.pending_object_group_decision().unwrap();
        assert_eq!(decision.minimum, number);
        assert_eq!(
            engine
                .project(player)
                .object_group
                .unwrap()
                .mulligan_again_available,
            Some(number < 3),
        );
        let selected = decision
            .candidates
            .iter()
            .take(number as usize)
            .rev()
            .map(|object| {
                engine
                    .state
                    .objects()
                    .get(*object)
                    .unwrap()
                    .representation
                    .card_like()
                    .unwrap()
                    .components()
                    .to_vec()
            })
            .collect::<Vec<_>>();
        bottom(&mut engine, true);
        let library = cards(&engine, player, ZoneKind::Library);
        let bottom_components = library
            .iter()
            .take(number as usize)
            .rev()
            .map(|object| {
                engine
                    .state
                    .objects()
                    .get(*object)
                    .unwrap()
                    .representation
                    .card_like()
                    .unwrap()
                    .components()
                    .to_vec()
            })
            .collect::<Vec<_>>();
        assert_eq!(bottom_components, selected, "chosen top-to-bottom order");
        assert_eq!(
            cards(&engine, player, ZoneKind::Hand).len(),
            3 - number as usize
        );
        assert_eq!(cards(&engine, other, ZoneKind::Hand), kept_hand);
        engine = restore(&engine);
    }
    assert!(
        !engine
            .project(player)
            .actions
            .iter()
            .any(|offer| offer.kind == VisibleActionKind::Mulligan)
    );
    let outcome = engine.submit(meta(&engine, player, 200), MagicCommand::Mulligan);
    assert!(matches!(
        outcome,
        MagicOutcome::Rejected(CommandRejection::OpeningHandClosed)
    ));
    declare(&mut engine, player, false);
    assert_eq!(
        engine.player(player).unwrap().opening_hand.status,
        OpeningHandStatus::Kept
    );
    assert_eq!(engine.active_flow().turn.phase, PhaseKind::Beginning);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn multiplayer_first_mulligan_is_free_and_kept_players_do_not_stop_redraws() {
    for count in [3, 4] {
        let mut engine = setup(count, 3);
        let player = PlayerId(2);
        let order = mulligan::players(&engine.state);
        for current in order {
            declare(&mut engine, current, current == player);
        }
        assert!(engine.in_flight.is_none());
        assert_eq!(cards(&engine, player, ZoneKind::Hand).len(), 3);
        assert_eq!(
            engine.player(player).unwrap().opening_hand.mulligans_taken,
            1
        );
        assert_eq!(mulligan::next_player(&engine), Some(player));
        engine = restore(&engine);
        declare(&mut engine, player, true);
        assert_eq!(engine.pending_object_group_decision().unwrap().minimum, 1);
        bottom(&mut engine, false);
        assert_eq!(cards(&engine, player, ZoneKind::Hand).len(), 2);
        declare(&mut engine, player, false);
        assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    }
}

#[test]
fn mulligan_bottom_rejects_wrong_player_stale_choices_and_foreign_cards() {
    let mut engine = setup(2, 3);
    declare(&mut engine, PlayerId(2), true);
    declare(&mut engine, PlayerId(1), false);
    let decision = engine.pending_object_group_decision().unwrap();
    let cursor = engine.in_flight.as_ref().unwrap();
    let command_meta = meta(&engine, PlayerId(2), cursor.meta.command_id.0);
    let command = MagicCommand::ChooseObjectGroup {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        objects: vec![decision.candidates[0]],
    };
    let mut wrong_player = command_meta;
    wrong_player.player = PlayerId(1);
    wrong_player.actor = ActorId(101);
    let mut stale = command_meta;
    stale.base_revision.0 += 1;
    let mut invalid_decision = command.clone();
    if let MagicCommand::ChooseObjectGroup {
        decision_revision, ..
    } = &mut invalid_decision
    {
        decision_revision.0 += 1;
    }
    let foreign = cards(&engine, PlayerId(1), ZoneKind::Hand)[0];
    let invalid_objects = [vec![foreign], vec![], vec![decision.candidates[0]; 2]];
    let mut attempts = vec![
        (wrong_player, command.clone()),
        (stale, command.clone()),
        (command_meta, invalid_decision),
    ];
    for objects in invalid_objects {
        attempts.push((
            command_meta,
            MagicCommand::ChooseObjectGroup {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                objects,
            },
        ));
    }
    for (meta, command) in attempts {
        let before = engine.serialization_record();
        assert!(matches!(
            engine.submit(meta, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.serialization_record(), before);
    }
    assert!(matches!(
        engine.submit(command_meta, command),
        MagicOutcome::Committed(_)
    ));
}

#[test]
fn starting_player_choice_precedes_dealing_both_hands() {
    let chooser = PlayerId(2);
    let opponent = PlayerId(1);
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let mountain = pack.id_for_oracle(MOUNTAIN).unwrap();
    let topology = TopologyDescriptor::standard_two_player([opponent, chooser], 20.into());
    for on_play in [false, true] {
        let mut engine = MagicEngine::new_with_starting_player_choice(
            MatchId([71; 16]),
            [72; 32],
            pack.clone(),
            &topology,
            vec![
                (opponent, vec![mountain; 12]),
                (chooser, vec![mountain; 12]),
            ],
            &[],
            chooser,
        )
        .unwrap();
        assert_eq!(engine.project(chooser).turn.ordinal, 0);
        let choices = |engine: &MagicEngine, player| {
            engine
                .project(player)
                .actions
                .iter()
                .map(|offer| offer.kind)
                .filter(|kind| {
                    matches!(
                        kind,
                        VisibleActionKind::PlayFirst | VisibleActionKind::DrawFirst
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            choices(&engine, chooser),
            [VisibleActionKind::PlayFirst, VisibleActionKind::DrawFirst]
        );
        assert!(choices(&engine, opponent).is_empty());
        let answer = MagicCommand::ChooseStartingPlayer { on_play };
        assert!(matches!(
            engine.submit(meta(&engine, opponent, 1), answer.clone()),
            MagicOutcome::Rejected(CommandRejection::OpeningHandClosed),
        ));
        for player in [chooser, opponent] {
            assert!(cards(&engine, player, ZoneKind::Hand).is_empty());
            assert_eq!(cards(&engine, player, ZoneKind::Library).len(), 12);
        }
        let original = engine.initial_state().clone();
        committed(&engine.submit(meta(&engine, chooser, 1), answer));
        let first = if on_play { chooser } else { opponent };
        assert_eq!(mulligan::next_player(&engine), Some(first));
        assert!(choices(&engine, chooser).is_empty());
        for player in [chooser, opponent] {
            assert_eq!(cards(&engine, player, ZoneKind::Hand).len(), 7);
            assert_eq!(cards(&engine, player, ZoneKind::Library).len(), 5);
        }
        declare(&mut engine, first, false);
        declare(&mut engine, if on_play { opponent } else { chooser }, false);
        assert_eq!(engine.project(first).turn.active_player, Some(first));
        assert_eq!(
            MagicEngine::production_replay(original, engine.batches()).unwrap(),
            *engine.state(),
        );
    }
}
