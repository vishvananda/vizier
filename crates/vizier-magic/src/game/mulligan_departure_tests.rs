use super::*;

fn concede(engine: &mut MagicEngine, player: PlayerId) {
    let command_meta = meta(engine, player, engine.state.revision.0 + 500);
    let mut restored = restore(engine);
    let outcome = engine.submit(command_meta, MagicCommand::Concede);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        restored.submit(command_meta, MagicCommand::Concede),
        outcome
    );
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let after = engine.serialization_record();
    assert_eq!(engine.submit(command_meta, MagicCommand::Concede), outcome);
    assert_eq!(engine.serialization_record(), after);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state,
    );
}

#[test]
fn last_decider_departure_completes_the_joint_mulligan_round() {
    let mut engine = setup(3, 3);
    let first = PlayerId(2);
    let kept = PlayerId(3);
    let hand = cards(&engine, first, ZoneKind::Hand);
    let kept_hand = cards(&engine, kept, ZoneKind::Hand);
    declare(&mut engine, first, true);
    declare(&mut engine, kept, false);
    concede(&mut engine, PlayerId(1));
    assert_ne!(cards(&engine, first, ZoneKind::Hand), hand);
    assert_eq!(cards(&engine, kept, ZoneKind::Hand), kept_hand);
    assert_eq!(
        engine.player(first).unwrap().opening_hand.mulligans_taken,
        1
    );
    assert_eq!(mulligan::next_player(&engine), Some(first));
    assert!(
        engine.pending_object_group_decision().is_none(),
        "free multiplayer mulligan"
    );
    declare(&mut engine, first, false);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    restore(&engine);
}

#[test]
fn departure_of_last_unkept_player_starts_the_first_turn() {
    let mut engine = setup(3, 3);
    declare(&mut engine, PlayerId(2), false);
    declare(&mut engine, PlayerId(3), false);
    concede(&mut engine, PlayerId(1));
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    assert_eq!(engine.priority_holder(), Some(PlayerId(2)));
    restore(&engine);
}

#[test]
fn departed_starting_player_is_skipped_before_the_first_turn() {
    let mut engine = setup(3, 3);
    concede(&mut engine, PlayerId(2));
    declare(&mut engine, PlayerId(3), false);
    declare(&mut engine, PlayerId(1), false);
    assert_eq!(engine.active_player(), Some(PlayerId(3)));
    assert_eq!(engine.priority_holder(), Some(PlayerId(3)));
    assert_eq!(engine.active_flow().turn.ordinal, 1);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    let hand = cards(&engine, PlayerId(3), ZoneKind::Hand).len();
    for player in [PlayerId(3), PlayerId(1)] {
        let command_meta = meta(&engine, player, engine.state.revision.0 + 800);
        assert!(matches!(
            engine.submit(command_meta, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Draw));
    assert_eq!(cards(&engine, PlayerId(3), ZoneKind::Hand).len(), hand + 1);
    restore(&engine);
}

#[test]
fn opening_draw_depends_on_the_game_topology() {
    for count in [2, 3, 4] {
        let mut engine = setup(count, 3);
        while let Some(player) = mulligan::next_player(&engine) {
            declare(&mut engine, player, false);
        }
        for _ in 0..count {
            let player = engine.priority_holder().unwrap();
            let command_meta = meta(&engine, player, engine.state.revision.0 + 800);
            assert!(matches!(
                engine.submit(command_meta, MagicCommand::PassPriority),
                MagicOutcome::Committed(_)
            ));
        }
        assert_eq!(
            cards(&engine, PlayerId(2), ZoneKind::Hand).len(),
            if count == 2 { 3 } else { 4 }
        );
        assert_eq!(
            engine.active_flow().turn.step,
            if count == 2 {
                None
            } else {
                Some(StepKind::Draw)
            }
        );
        restore(&engine);
    }
}

#[test]
fn departure_of_the_last_bottoming_player_releases_kept_players() {
    let mut engine = setup(3, 3);
    declare(&mut engine, PlayerId(2), true);
    declare(&mut engine, PlayerId(3), false);
    declare(&mut engine, PlayerId(1), false);
    declare(&mut engine, PlayerId(2), true);
    assert!(engine.pending_object_group_decision().is_some());
    concede(&mut engine, PlayerId(2));
    assert!(engine.pending_object_group_decision().is_none());
    assert_eq!(engine.active_player(), Some(PlayerId(3)));
    assert_eq!(engine.priority_holder(), Some(PlayerId(3)));
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    restore(&engine);
}

#[test]
fn concession_rebuilds_surviving_bottom_choices_and_rejects_stale_answers() {
    for departing in [PlayerId(2), PlayerId(1)] {
        let mut engine = setup(4, 3);
        for _ in 0..2 {
            for player in [PlayerId(2), PlayerId(3), PlayerId(4), PlayerId(1)] {
                declare(&mut engine, player, true);
            }
        }
        let choice = engine.pending_object_group_decision().unwrap();
        let cursor = engine.in_flight.as_ref().unwrap();
        let original = engine.idempotency[&(cursor.meta.actor, cursor.meta.command_id)].clone();
        let mut answer_meta = meta(&engine, choice.player, cursor.meta.command_id.0);
        answer_meta.base_revision = cursor.meta.base_revision;
        let stale = MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![choice.candidates[0]],
        };
        concede(&mut engine, departing);
        let next = engine.pending_object_group_decision().unwrap();
        assert_eq!(
            next.player,
            if departing == PlayerId(2) {
                PlayerId(3)
            } else {
                PlayerId(2)
            }
        );
        assert_ne!(next.expected_revision, choice.expected_revision);
        assert_eq!(
            engine.submit(original.meta, original.command),
            original.outcome
        );
        let before = engine.state.clone();
        assert!(matches!(
            engine.submit(answer_meta, stale),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.state, before);
        engine = restore(&engine);
        for _ in 0..3 {
            bottom(&mut engine, false);
            engine = restore(&engine);
        }
        assert!(engine.pending_object_group_decision().is_none());
        while let Some(player) = mulligan::next_player(&engine) {
            declare(&mut engine, player, false);
        }
        assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
        restore(&engine);
    }
}
