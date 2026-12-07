use super::*;

#[path = "subgame_entry_value_tests.rs"]
mod entry_values;

const CHOICE_SPELL: &str = "00000000-0000-4000-8000-000000000987";
const CHOICE_SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000987","name":"Choice Spark","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choice Spark deals 1 damage to any target."}"#;

fn concede_after_restore(engine: &mut MagicEngine, loser: PlayerId, command: u64) {
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore pending child choice");
    let meta = meta(engine, loser, command);
    let outcome = engine.submit(meta, MagicCommand::Concede);
    committed(&outcome);
    assert_eq!(restored.submit(meta, MagicCommand::Concede), outcome);
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let after = engine.serialization_record();
    assert_eq!(engine.submit(meta, MagicCommand::Concede), outcome);
    assert_eq!(engine.serialization_record(), after);
    assert_eq!(engine.state.active_game_id(), engine.state.root_game);
    assert_eq!(engine.state.status(), &MatchStatus::InProgress);
    assert!(engine.in_flight.is_none());
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().life,
        if loser == PlayerId(1) {
            10_i64.into()
        } else {
            21_i64.into()
        },
    );
    assert_eq!(
        engine.player(PlayerId(2)).unwrap().life,
        if loser == PlayerId(2) {
            9_i64.into()
        } else {
            19_i64.into()
        },
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
    MagicEngine::from_serialization_record(engine.pack.clone(), after)
        .expect("restore after interrupted choice and child return");
}

#[test]
fn conceding_a_child_with_a_mulligan_choice_keeps_the_committed_mulligan() {
    for loser in [PlayerId(1), PlayerId(2)] {
        let mut engine = engine([10, 10]);
        let mut command = 1;
        start(&mut engine, &mut command);
        for _ in 0..2 {
            let player = crate::game::mulligan::next_player(&engine).unwrap();
            submit(&mut engine, player, &mut command, MagicCommand::Mulligan);
        }
        let choice = engine
            .pending_object_group_decision()
            .expect("bottom-card choice");
        let stale_meta = meta(&engine, choice.player, command + 1);
        let stale_answer = MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![choice.candidates[0]],
        };
        let cursor = engine.in_flight.as_ref().unwrap();
        let original = engine.idempotency[&(cursor.meta.actor, cursor.meta.command_id)].clone();
        assert!(matches!(original.outcome, MagicOutcome::Committed(_)));
        concede_after_restore(&mut engine, loser, command);
        assert_eq!(
            engine.submit(original.meta, original.command),
            original.outcome
        );
        let state = engine.state.clone();
        assert!(matches!(
            engine.submit(stale_meta, stale_answer),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.state, state);
        assert!(engine.pending_object_group_decision().is_none());
    }
}

#[test]
fn conceding_a_child_cancels_an_uncommitted_spell_choice_without_replaying_it() {
    for loser in [PlayerId(1), PlayerId(2)] {
        let (mut engine, command, cast_meta, cast) = pending_child_spell();
        let choice = engine.pending_target_decision().unwrap();
        let answer = choice.choose_single(Target::Player(PlayerId(2))).unwrap();
        concede_after_restore(&mut engine, loser, command);
        assert_eq!(
            engine.submit(cast_meta, cast),
            MagicOutcome::DecisionAborted
        );
        let state = engine.state.clone();
        assert!(matches!(
            engine.submit(cast_meta, answer),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.state, state);
        assert!(engine.pending_target_decision().is_none());
        assert!(engine.stack_objects().is_empty());
    }
}

pub(super) fn pending_child_spell() -> (MagicEngine, u64, MagicCommandMeta, MagicCommand) {
    let mut engine = engine_with_source([10, 10], [CHOICE_SPELL, FOREST], CHOICE_SOURCE);
    let mut command = 1;
    start(&mut engine, &mut command);
    keep_opening(&mut engine, &mut command);
    if engine.priority_holder() != Some(PlayerId(1)) {
        let player = engine.priority_holder().unwrap();
        pass(&mut engine, player, &mut command);
    }
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CHOICE_SPELL);
    let cast_meta = meta(&engine, PlayerId(1), command);
    let cast = MagicCommand::CastSpell { object: card };
    assert!(matches!(
        engine.submit(cast_meta, cast.clone()),
        MagicOutcome::Suspended(_)
    ));
    (engine, command + 1, cast_meta, cast)
}

#[test]
fn interrupted_child_return_restores_each_work_slice_and_matches_both_execution_modes() {
    for mode in [
        crate::ExecutionMode::Checked,
        crate::ExecutionMode::Production,
    ] {
        let (mut engine, command, cast_meta, cast) = pending_child_spell();
        engine.set_execution_mode(mode);
        let mut uninterrupted = engine.clone();
        let meta = meta(&engine, PlayerId(2), command);
        let expected = uninterrupted.submit(meta, MagicCommand::Concede);
        committed(&expected);
        let safe_state = engine.state.clone();
        let safe_batches = engine.batches.len();
        engine.set_work_budget(1).unwrap();
        let mut outcome = engine.submit_tracked(meta, MagicCommand::Concede).outcome;
        let mut yields = 0;
        while matches!(outcome, MagicOutcome::WorkYield(_)) {
            yields += 1;
            assert!(yields < 10, "bounded child return");
            assert_eq!(engine.state, safe_state);
            assert_eq!(engine.batches.len(), safe_batches);
            let mut restored = MagicEngine::from_serialization_record(
                engine.pack.clone(),
                engine.serialization_record(),
            )
            .expect("restore interrupted child return work");
            restored.set_execution_mode(mode);
            let next = engine.resume_work_tracked().unwrap();
            assert_eq!(restored.resume_work_tracked(), Some(next.clone()));
            assert_eq!(
                restored.serialization_record(),
                engine.serialization_record()
            );
            outcome = next.outcome;
        }
        assert!(yields > 0);
        assert_eq!(outcome, expected);
        assert_eq!(engine.state, uninterrupted.state);
        assert_eq!(engine.batches, uninterrupted.batches);
        assert_eq!(engine.idempotency, uninterrupted.idempotency);
        assert_atomic_commit(&engine, &safe_state, safe_batches, meta, &outcome);
        assert_eq!(
            engine.submit(cast_meta, cast),
            MagicOutcome::DecisionAborted
        );
    }
}

#[test]
fn either_player_can_concede_a_subgame_during_setup_or_priority_after_restore() {
    for loser in [PlayerId(1), PlayerId(2)] {
        for keep_count in 0..=2 {
            let mut engine = engine([10, 10]);
            let mut command = 1;
            start(&mut engine, &mut command);
            let child = engine.state.active_game_id();
            for _ in 0..keep_count {
                let player = crate::game::mulligan::next_player(&engine).unwrap();
                submit(
                    &mut engine,
                    player,
                    &mut command,
                    MagicCommand::KeepOpeningHand,
                );
            }
            let mut restored = MagicEngine::from_serialization_record(
                engine.pack.clone(),
                engine.serialization_record(),
            )
            .expect("restore before child concession");
            let concession_meta = meta(&engine, loser, command);
            let result = engine.submit(concession_meta, MagicCommand::Concede);
            committed(&result);
            assert_eq!(
                restored.submit(concession_meta, MagicCommand::Concede),
                result
            );
            assert_eq!(
                engine.serialization_record(),
                restored.serialization_record()
            );
            let returned = engine.serialization_record();
            assert_eq!(
                engine.submit(concession_meta, MagicCommand::Concede),
                result
            );
            assert_eq!(engine.serialization_record(), returned);
            assert_eq!(engine.state.active_game_id(), engine.state.root_game);
            assert_eq!(engine.state.status(), &MatchStatus::InProgress);
            assert!(matches!(
                engine.state.instances.record(child).unwrap().status(),
                GameInstanceStatus::Retired { .. }
            ));
            for (player, before) in [(PlayerId(1), 21), (PlayerId(2), 19)] {
                assert_eq!(
                    engine.player(player).unwrap().life,
                    (if player == loser { before / 2 } else { before }).into()
                );
                assert!(matches!(
                    engine.player(player).unwrap().participation,
                    crate::state::PlayerParticipation::Playing
                ));
                assert_eq!(
                    engine
                        .objects_in(engine.location(ZoneKind::Library, Some(player)))
                        .len(),
                    10
                );
            }
            assert!(engine.stack_objects().is_empty());
            assert_eq!(engine.priority_holder(), Some(PlayerId(1)));
            assert_eq!(
                MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                    .expect("concession and parent resumption replay"),
                engine.state
            );
        }
    }
}
