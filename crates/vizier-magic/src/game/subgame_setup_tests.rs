use super::*;
use crate::EngineFault;
use crate::game::opening_hands;
use crate::state::{EndReason, GameInstanceStatus, MatchStatus, PhaseKind, StepKind, WinLossDraw};

const PLAYERS: [PlayerId; 2] = [PlayerId(1), PlayerId(2)];

#[test]
fn child_mulligan_preserves_the_initial_short_draw_until_first_upkeep() {
    let mut engine = child_with_libraries([3, 7]);
    let parent = engine.state.root_instance().clone();
    let events = opening_hands::prepare(&engine, &PLAYERS, 7, false, None).unwrap();
    committed(&engine.commit(
        meta(&engine, PLAYERS[0], 1),
        RulesSource::Rule(RuleTag(103)),
        events,
    ));
    committed(&engine.submit(meta(&engine, PLAYERS[0], 2), MagicCommand::Mulligan));
    committed(&engine.submit(meta(&engine, PLAYERS[1], 3), MagicCommand::KeepOpeningHand));
    assert_eq!(engine.player(PLAYERS[0]).unwrap().failed_draw_attempts, 8);
    assert_eq!(
        engine.state.active_instance().status,
        GameInstanceStatus::Running
    );
    let decision = engine.pending_object_group_decision().unwrap();
    let command = MagicCommand::ChooseObjectGroup {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        objects: vec![decision.candidates[0]],
    };
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    let command_meta = meta(&engine, PLAYERS[0], 3);
    let outcome = engine.submit(command_meta, command.clone());
    committed(&outcome);
    assert_eq!(restored.submit(command_meta, command), outcome);
    assert_eq!(engine.player(PLAYERS[0]).unwrap().failed_draw_attempts, 8);
    assert_eq!(
        engine.state.active_instance().status,
        GameInstanceStatus::Running
    );
    committed(&engine.submit(meta(&engine, PLAYERS[0], 4), MagicCommand::KeepOpeningHand));
    assert_setup_result(&engine, [3, 7]);
    assert_eq!(engine.state.root_instance(), &parent);
    assert_eq!(engine.state.status(), &MatchStatus::InProgress);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

fn child_with_libraries(counts: [usize; 2]) -> MagicEngine {
    let mut engine = engine();
    let libraries = PLAYERS.map(|player| {
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .to_vec()
    });
    let child = select_child(&mut engine);
    for (cards, count) in libraries.into_iter().zip(counts) {
        for card in cards.into_iter().take(count) {
            move_card(&mut engine, card, ZoneKind::Library);
        }
    }
    let flow = engine
        .state
        .instances
        .get_mut(child.game)
        .unwrap()
        .flows
        .get_mut(child.flow)
        .unwrap();
    flow.turn.phase = PhaseKind::Beginning;
    flow.turn.step = Some(StepKind::Untap);
    flow.priority = PriorityState::Unavailable;
    reset_history(&mut engine);
    engine
}

#[test]
fn child_opening_deals_available_cards_and_defers_short_library_losses() {
    for counts in [[0, 7], [7, 0], [3, 2], [7, 7]] {
        let mut engine = child_with_libraries(counts);
        let before = engine.serialization_record();
        let parent = engine.state.root_instance().clone();
        let events =
            opening_hands::prepare(&engine, &PLAYERS, 7, false, None).expect("opening deal");
        assert_eq!(
            events,
            opening_hands::prepare(&engine, &PLAYERS, 7, false, None).unwrap()
        );
        assert_eq!(
            engine.serialization_record(),
            before,
            "preparation is read-only"
        );
        committed(&engine.commit(
            meta(&engine, PLAYERS[0], 1),
            RulesSource::Rule(RuleTag(103)),
            events,
        ));
        for (player, count) in PLAYERS.into_iter().zip(counts) {
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                    .len(),
                count
            );
            assert!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(player)))
                    .is_empty()
            );
            assert_eq!(
                engine.player(player).unwrap().failed_draw_attempts,
                u32::try_from(7 - count).unwrap()
            );
            let view = engine.project(player);
            assert_eq!(
                view.players
                    .iter()
                    .find(|visible| visible.id == player)
                    .unwrap()
                    .hand
                    .len(),
                count
            );
            assert!(
                view.players
                    .iter()
                    .find(|visible| visible.id != player)
                    .unwrap()
                    .hand
                    .is_empty()
            );
        }
        assert_eq!(
            engine.state.active_instance().status,
            GameInstanceStatus::Running
        );
        let mut restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("checkpoint during child opening");
        for (index, player) in PLAYERS.into_iter().enumerate() {
            let command_id = u64::try_from(index).unwrap() + 2;
            let outcome = engine.submit(
                meta(&engine, player, command_id),
                MagicCommand::KeepOpeningHand,
            );
            committed(&outcome);
            assert_eq!(
                outcome,
                restored.submit(
                    meta(&restored, player, command_id),
                    MagicCommand::KeepOpeningHand
                )
            );
            if index == 0 {
                assert_eq!(
                    engine.state.active_instance().status,
                    GameInstanceStatus::Running
                );
            }
        }
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );
        assert_eq!(engine.state.root_instance(), &parent);
        assert_eq!(engine.state.status(), &MatchStatus::InProgress);
        assert_setup_result(&engine, counts);
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("opening replay"),
            engine.state
        );
    }
}

fn assert_setup_result(engine: &MagicEngine, counts: [usize; 2]) {
    if counts == [7, 7] {
        assert_eq!(
            engine.state.active_instance().status,
            GameInstanceStatus::Running
        );
        assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
        return;
    }
    let GameInstanceStatus::Complete {
        outcomes, reason, ..
    } = &engine.state.active_instance().status
    else {
        panic!("a short opening draw must lose at first upkeep")
    };
    assert_eq!(*reason, EndReason::EmptyLibrary);
    for (player, count) in PLAYERS.into_iter().zip(counts) {
        let expected = if counts.iter().all(|count| *count < 7) {
            WinLossDraw::Draw
        } else if count < 7 {
            WinLossDraw::Loss
        } else {
            WinLossDraw::Win
        };
        assert_eq!(
            outcomes
                .iter()
                .find(|outcome| outcome.player == player)
                .unwrap()
                .result,
            expected
        );
    }
}

#[test]
fn invalid_opening_preparation_never_mutates_the_live_engine() {
    let engine = child_with_libraries([3, 2]);
    let before = engine.serialization_record();
    for players in [&[PlayerId(1), PlayerId(1)][..], &[PlayerId(3)][..]] {
        assert_eq!(
            opening_hands::prepare(&engine, players, 7, false, None),
            Err(EngineFault::DrawPlayer)
        );
    }
    assert_eq!(
        opening_hands::prepare(&engine, &PLAYERS, usize::MAX, false, None),
        Err(EngineFault::DrawCountOverflow)
    );
    assert_eq!(
        opening_hands::prepare(&engine, &PLAYERS, 7, true, None),
        Err(EngineFault::ZoneChange)
    );
    assert_eq!(engine.serialization_record(), before);
}
